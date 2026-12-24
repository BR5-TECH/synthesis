//! What a VM costs, from the price list of AWS (AWP-FR-TIXM, AWP-FR-NYXZ).

use std::collections::{BTreeSet, HashMap};
use std::sync::Mutex;

use serde_json::{json, Value};

use super::api::Client;
use super::{BASE_IOPS, BASE_THROUGHPUT_MIB};
use crate::compute::size::DiskSize;
use crate::compute::{ComputeError, ERR_PROVIDER_INVALID, ERR_PROVISIONING_FAILED};

pub const CURRENCY: &str = "USD";
/// The price of a public IPv4 address, which is the same in each region.
pub const ADDRESS_HOURLY: f64 = 0.005;
/// AWP-FR-OKJR: the requests at the same time.
const AT_ONE_TIME: usize = 6;
/// AWS counts a month as this number of hours.
const HOURS_OF_A_MONTH: f64 = 730.0;

/// Every product of EC2 that the filters accept.
fn products(client: &Client, fields: &[(&str, &str)]) -> Result<Vec<Value>, ComputeError> {
    let filters: Vec<Value> = [("regionCode", client.region.as_str())]
        .iter()
        .chain(fields)
        .map(|(field, value)| json!({ "Type": "TERM_MATCH", "Field": field, "Value": value }))
        .collect();
    let mut products = Vec::new();
    let mut next: Option<String> = None;
    loop {
        let mut request = json!({
            "ServiceCode": "AmazonEC2",
            "FormatVersion": "aws_v1",
            "MaxResults": 100,
            "Filters": filters,
        });
        if let Some(token) = &next {
            request["NextToken"] = json!(token);
        }
        let page = client.products(&request)?;
        let listed = page["PriceList"].as_array().cloned().unwrap_or_default();
        // Each product is JSON in a string.
        products.extend(
            listed.iter().filter_map(|text| serde_json::from_str::<Value>(text.as_str()?).ok()),
        );
        match page["NextToken"].as_str() {
            Some(token) if !token.is_empty() && next.as_deref() != Some(token) => {
                next = Some(token.to_string())
            }
            _ => return Ok(products),
        }
    }
}

/// The on-demand price of one unit of a product.
fn on_demand(product: &Value) -> Option<f64> {
    let terms = product["terms"]["OnDemand"].as_object()?;
    let prices = terms.values().filter_map(|term| term["priceDimensions"].as_object());
    prices
        .flat_map(|dimensions| dimensions.values())
        .find_map(|price| price["pricePerUnit"][CURRENCY].as_str()?.parse().ok())
}

/// The fields of the one on-demand Linux price of an instance type.
const LINUX: [(&str, &str); 4] = [
    ("operatingSystem", "Linux"),
    ("tenancy", "Shared"),
    ("preInstalledSw", "NA"),
    ("capacitystatus", "Used"),
];

/// The hourly price of each instance type that `field` selects.
fn instances(client: &Client, field: (&str, &str)) -> Result<HashMap<String, f64>, ComputeError> {
    let fields: Vec<_> = LINUX.iter().copied().chain([field]).collect();
    let products = products(client, &fields)?;
    let priced = products.iter().filter_map(|product| {
        let name = product["product"]["attributes"]["instanceType"].as_str()?;
        Some((name.to_string(), on_demand(product)?))
    });
    Ok(priced.collect())
}

/// What a `gp3` disk costs in one hour. The base speed costs nothing more.
pub fn disk(client: &Client, disk: &DiskSize) -> Result<f64, ComputeError> {
    let products = products(client, &[("volumeApiName", "gp3")])?;
    // The start of the usage type names the region.
    let monthly = |usage: &str| {
        let of_usage = |product: &&Value| {
            let found = product["product"]["attributes"]["usagetype"].as_str().unwrap_or_default();
            found.ends_with(usage)
        };
        products.iter().find(of_usage).and_then(on_demand).ok_or_else(|| {
            ComputeError::new(
                ERR_PROVISIONING_FAILED,
                "AWS gives no price of a disk in this region.",
            )
        })
    };
    let mut price = monthly("EBS:VolumeUsage.gp3")? * f64::from(disk.gb);
    let above = |speed: Option<u32>, base: u32| {
        speed.map(|speed| speed.saturating_sub(base)).filter(|more| *more > 0).map(f64::from)
    };
    if let Some(iops) = above(disk.iops, BASE_IOPS) {
        price += monthly("EBS:VolumeP-IOPS.gp3")? * iops;
    }
    if let Some(throughput) = above(disk.throughput_mib, BASE_THROUGHPUT_MIB) {
        // The price list counts this in GiB/s.
        price += monthly("EBS:VolumeP-Throughput.gp3")? * throughput / 1024.0;
    }
    Ok(price / HOURS_OF_A_MONTH)
}

/// The hourly price of one instance type.
pub fn instance(client: &Client, kind: &str) -> Result<f64, ComputeError> {
    instances(client, ("instanceType", kind))?.remove(kind).ok_or_else(|| {
        ComputeError::new(
            ERR_PROVIDER_INVALID,
            "AWS does not offer this instance type in this region.",
        )
    })
}

/// The hourly price of each type with one of these processor counts.
pub fn by_processors(
    client: &Client,
    counts: &BTreeSet<u64>,
) -> Result<HashMap<String, f64>, ComputeError> {
    // The price list is slow, so some counts go at the same time.
    let waiting = Mutex::new(counts.iter());
    let next = || waiting.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).next();
    let work = || {
        let mut found = HashMap::new();
        while let Some(count) = next() {
            found.extend(instances(client, ("vcpu", &count.to_string()))?);
        }
        Ok(found)
    };
    let parts: Vec<_> = std::thread::scope(|scope| {
        let workers = AT_ONE_TIME.min(counts.len());
        let asked: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        asked.into_iter().map(|part| part.join()).collect()
    });
    let mut prices = HashMap::new();
    for part in parts {
        let part: Result<HashMap<String, f64>, ComputeError> = part.map_err(|_| {
            ComputeError::new(ERR_PROVISIONING_FAILED, "The price list of AWS could not be read.")
        })?;
        prices.extend(part?);
    }
    Ok(prices)
}
