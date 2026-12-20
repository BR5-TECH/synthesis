//! FOR-FR-HWEL, FOR-FR-AXZY, SPL-FR-ILGH, DIB-FR-IJHY: the records of each
//! operation. No record carries an item name, a description, a prompt, or an
//! agent message: ids, codes, counts, and durations only.

use std::time::Instant;

use tauri::{AppHandle, Runtime};

use crate::factory::FactoryError;
use crate::logging::{log_debug, log_info, log_warn, Domain, Fields, LogBuffer};

/// One operation, from its start to its outcome.
pub struct Op<'a, R: Runtime> {
    pub app: &'a AppHandle<R>,
    pub buffer: &'static LogBuffer,
    pub name: &'static str,
    started: Instant,
}

impl<'a, R: Runtime> Op<'a, R> {
    /// FOR-FR-HWEL: the start of an operation.
    pub fn start(app: &'a AppHandle<R>, buffer: &'static LogBuffer, name: &'static str) -> Self {
        log_debug(
            app,
            buffer,
            &[Domain::Backend],
            "factory operation started",
            crate::log_fields! { "operation" => name },
        );
        Op { app, buffer, name, started: Instant::now() }
    }

    pub fn ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// FOR-FR-HWEL, FOR-FR-AXZY: log a refusal, handled or not, and return it.
    pub fn refuse(&self, error: FactoryError) -> FactoryError {
        log_warn(
            self.app,
            self.buffer,
            &[Domain::Backend],
            "factory operation refused",
            crate::log_fields! {
                "operation" => self.name,
                "code" => &error.code,
                "ms" => self.ms(),
            },
        );
        error
    }

    /// FOR-FR-HWEL: the outcome of an operation, with its counts.
    pub fn done(&self, mut fields: Fields) {
        fields.insert("operation".into(), self.name.into());
        fields.insert("ms".into(), self.ms().into());
        log_info(self.app, self.buffer, &[Domain::Backend], "factory operation done", fields);
    }

    /// A refusal of one part of an operation that does not end it.
    pub fn note(&self, message: &str, fields: Fields) {
        let mut fields = fields;
        fields.insert("operation".into(), self.name.into());
        log_warn(self.app, self.buffer, &[Domain::Backend], message, fields);
    }
}
