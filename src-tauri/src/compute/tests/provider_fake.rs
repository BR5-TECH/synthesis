//! A second provider, which no run logic and no SSH code names
//! (CPV-FR-ONEP).

use std::sync::{Arc, Mutex};

use crate::compute::ledger::Ledger;
use crate::compute::provider::{ComputeProvider, MachineRequest, PriceQuote, VendorMachine};
use crate::compute::{ComputeError, ERR_CAPACITY};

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
}

impl ComputeProvider for FakeProvider {
    fn quote(&self) -> Result<PriceQuote, ComputeError> {
        Ok(PriceQuote { hourly: 0.012, currency: "EUR".to_string() })
    }

    fn provision(&self, request: &MachineRequest) -> Result<VendorMachine, ComputeError> {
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
            running: true,
            labels: request.labels.clone(),
            created_at: None,
        };
        machines.push(machine.clone());
        Ok(machine)
    }

    fn status(&self, vendor_id: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(self.machines.lock().unwrap().iter().find(|m| m.vendor_id == vendor_id).cloned())
    }

    fn find(&self, name: &str) -> Result<Option<VendorMachine>, ComputeError> {
        Ok(self.machines.lock().unwrap().iter().find(|m| m.name == name).cloned())
    }

    fn start(&self, vendor_id: &str) -> Result<(), ComputeError> {
        for machine in self.machines.lock().unwrap().iter_mut() {
            if machine.vendor_id == vendor_id {
                machine.running = true;
            }
        }
        Ok(())
    }

    fn destroy(&self, vendor_id: &str) -> Result<(), ComputeError> {
        self.destroying.store(true, std::sync::atomic::Ordering::SeqCst);
        let _held = self.gate.lock().unwrap();
        self.destroyed.lock().unwrap().push(vendor_id.to_string());
        self.machines.lock().unwrap().retain(|m| m.vendor_id != vendor_id);
        Ok(())
    }

    fn list(&self) -> Result<Vec<VendorMachine>, ComputeError> {
        Ok(self.machines.lock().unwrap().clone())
    }
}
