//! A second provider, which no run logic and no SSH code names
//! (CPV-FR-ONEP).

use std::sync::{Arc, Mutex};

use crate::compute::ledger::Ledger;
use crate::compute::provider::{
    ComputeProvider, MachineRequest, Power, PriceQuote, Purpose, Quote, Resize, ServerType,
    VendorMachine, LABEL_HOST, LABEL_MANAGED,
};
use crate::compute::{ComputeError, ERR_CAPACITY, ERR_PROVIDER_INVALID};

#[derive(Default)]
pub(crate) struct FakeProvider {
    pub(crate) machines: Mutex<Vec<VendorMachine>>,
    /// Each call of `provision`, with whether the ledger named it already.
    pub(crate) creates: Mutex<Vec<(String, bool)>>,
    pub(crate) destroyed: Mutex<Vec<String>>,
    pub(crate) user_data: Mutex<Vec<String>>,
    /// The creates that answer "no capacity" before one succeeds.
    pub(crate) full: std::sync::atomic::AtomicU32,
    pub(crate) ledger: Mutex<Option<Arc<Ledger>>>,
    /// A test holds this lock to make a destroy wait.
    pub(crate) gate: Arc<Mutex<()>>,
    /// A destroy call started.
    pub(crate) destroying: std::sync::atomic::AtomicBool,
    /// The code with which the vendor refuses each delete.
    pub(crate) refuses: Mutex<Option<&'static str>>,
    /// The names that a key scan asked for, and whether each is in use.
    pub(crate) keys: Mutex<Vec<(String, bool)>>,
    /// The address that a VM gets when it is powered on.
    pub(crate) next_address: Mutex<Option<String>>,
    /// What each call for the firewall gives, and the owners that asked.
    pub(crate) firewall_changes: std::sync::atomic::AtomicBool,
    pub(crate) let_in: Mutex<Vec<String>>,
    pub(crate) firewall_refuses: Mutex<Option<&'static str>>,
    pub(crate) types: Mutex<Vec<ServerType>>,
    pub(crate) resizes: Mutex<Vec<Resize>>,
    /// The calls that fail before one succeeds, by the name of the operation.
    pub(crate) fails: Mutex<Vec<(&'static str, &'static str)>>,
    /// Only the first change of a size succeeds.
    pub(crate) refuses_second_resize: std::sync::atomic::AtomicBool,
    /// The reads by name that do not see a VM yet.
    pub(crate) not_listed: std::sync::atomic::AtomicU32,
    /// A graceful stop has no effect.
    pub(crate) hears_no_stop: std::sync::atomic::AtomicBool,
}

impl FakeProvider {
    fn may(&self, operation: &str) -> Result<(), ComputeError> {
        let mut fails = self.fails.lock().unwrap();
        match fails.iter().position(|(name, _)| *name == operation) {
            Some(at) => Err(ComputeError::new(fails.remove(at).1, "The vendor refused.")),
            None => Ok(()),
        }
    }

    fn find_id(&self, vendor_id: &str) -> Option<VendorMachine> {
        self.machines.lock().unwrap().iter().find(|m| m.vendor_id == vendor_id).cloned()
    }

    fn change(&self, vendor_id: &str, change: impl FnOnce(&mut VendorMachine)) {
        let mut machines = self.machines.lock().unwrap();
        machines.iter_mut().find(|m| m.vendor_id == vendor_id).map(change);
    }
}

impl ComputeProvider for FakeProvider {
    fn quote(&self) -> Result<Quote, ComputeError> {
        let price = PriceQuote { hourly: 0.012, currency: "EUR".to_string() };
        Ok(Quote { price, architecture: Some("amd64".to_string()), extra_cost: false })
    }

    fn remove_left_keys(
        &self,
        _purpose: Purpose,
        _owner: &str,
        in_use: &dyn Fn(&str) -> bool,
    ) -> Result<(), ComputeError> {
        self.keys.lock().unwrap().iter_mut().for_each(|(name, used)| *used = in_use(name));
        Ok(())
    }

    fn allow_access(&self, _purpose: Purpose, owner: &str) -> Result<bool, ComputeError> {
        self.let_in.lock().unwrap().push(owner.to_string());
        if let Some(code) = *self.firewall_refuses.lock().unwrap() {
            return Err(ComputeError::new(code, "The vendor refused."));
        }
        Ok(self.firewall_changes.load(std::sync::atomic::Ordering::SeqCst))
    }

    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError> {
        self.may("provision")?;
        let recorded = self
            .ledger
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|ledger| ledger.machine(&request.name).is_some());
        self.creates.lock().unwrap().push((request.name.clone(), recorded));
        self.user_data.lock().unwrap().push(request.user_data.clone());
        if self.full.load(std::sync::atomic::Ordering::SeqCst) > 0 {
            self.full.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            return Err(ComputeError::new(ERR_CAPACITY, "No capacity."));
        }
        let mut machines = self.machines.lock().unwrap();
        let machine = VendorMachine {
            vendor_id: format!("v{}", machines.len() + 1),
            name: request.name.clone(),
            address: Some("192.0.2.1".to_string()),
            power: Power::Running,
            labels: request.labels.clone(),
            ..Default::default()
        };
        machines.push(machine.clone());
        drop(machines);
        self.may("answer")?;
        Ok(machine)
    }

    fn server_types(&self) -> Result<Vec<ServerType>, ComputeError> {
        self.may("types")?;
        Ok(self.types.lock().unwrap().clone())
    }

    fn stop(&self, vendor_id: &str, force: bool) -> Result<(), ComputeError> {
        self.may("stop")?;
        if force || !self.hears_no_stop.load(std::sync::atomic::Ordering::SeqCst) {
            self.change(vendor_id, |machine| machine.power = Power::Stopped);
        }
        Ok(())
    }

    fn resize(&self, vendor_id: &str, size: &Resize) -> Result<(), ComputeError> {
        self.resizes.lock().unwrap().push(size.clone());
        let machine = self.find_id(vendor_id);
        if machine.is_some_and(|machine| machine.power != Power::Stopped) {
            return Err(ComputeError::new(ERR_PROVIDER_INVALID, "The machine runs."));
        }
        self.may("resize")?;
        let refuses = self.refuses_second_resize.load(std::sync::atomic::Ordering::SeqCst);
        if refuses && self.resizes.lock().unwrap().len() > 1 {
            return Err(ComputeError::new(ERR_CAPACITY, "The vendor refused."));
        }
        self.change(vendor_id, |machine| machine.server_type = Some(size.server_type.clone()));
        Ok(())
    }

    fn poll(&self) -> std::time::Duration {
        std::time::Duration::from_millis(1)
    }

    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError> {
        self.may("status")?;
        Ok(self.find_id(vendor_id))
    }

    fn find(&self, name: &str) -> Result<Option<VendorMachine>, ComputeError> {
        use std::sync::atomic::Ordering::SeqCst;
        let is_there = self.machines.lock().unwrap().iter().any(|m| m.name == name);
        if is_there && self.not_listed.load(SeqCst) > 0 {
            self.not_listed.fetch_sub(1, SeqCst);
            return Ok(None);
        }
        Ok(self.machines.lock().unwrap().iter().find(|m| m.name == name).cloned())
    }

    fn start(&self, vendor_id: &str) -> Result<(), ComputeError> {
        self.may("start")?;
        let next = self.next_address.lock().unwrap().clone();
        self.change(vendor_id, |machine| {
            machine.power = Power::Running;
            machine.address = next.or(machine.address.take());
        });
        Ok(())
    }

    fn destroy(&self, vendor_id: &str) -> Result<(), ComputeError> {
        self.destroying.store(true, std::sync::atomic::Ordering::SeqCst);
        let _held = self.gate.lock().unwrap();
        if let Some(code) = *self.refuses.lock().unwrap() {
            return Err(ComputeError::new(code, "The vendor refused."));
        }
        self.destroyed.lock().unwrap().push(vendor_id.to_string());
        self.machines.lock().unwrap().retain(|m| m.vendor_id != vendor_id);
        Ok(())
    }

    fn list(&self, purpose: Purpose) -> Result<Vec<VendorMachine>, ComputeError> {
        self.may("list")?;
        let has = |machine: &VendorMachine, label| machine.labels.contains_key(label);
        let mut machines = self.machines.lock().unwrap().clone();
        machines.retain(|machine| match purpose {
            Purpose::Run => has(machine, LABEL_MANAGED) || !has(machine, LABEL_HOST),
            Purpose::Host => has(machine, LABEL_HOST),
        });
        Ok(machines)
    }
}
