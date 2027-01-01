//! A runtime of tauri that shows nothing (`RNV-remote-environments.md`
//! RNV-FR-SVCE). It runs the tasks of the main thread, keeps the labels of its
//! windows, and answers each question about a screen with "none".
//!
//! Made from `test/mock_runtime.rs` of tauri 2.11 and kept current with 2.13, under the licence below.

// Copyright 2019-2024 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

#![allow(unused_variables)]

pub mod call;
mod window;

use self::window::{WindowlessWebview, WindowlessWindow};
use tauri_runtime::{
    dpi::{PhysicalPosition, PhysicalSize, Position, Size},
    monitor::Monitor,
    webview::{DetachedWebview, PendingWebview},
    window::{
        CursorIcon, DetachedWindow, DetachedWindowWebview, PendingWindow, RawWindow, WindowBuilder,
        WindowBuilderBase, WindowEvent, WindowId,
    },
    DeviceEventFilter, Error, EventLoopProxy, ExitRequestedEventAction, Icon, ProgressBarState,
    Result, RunEvent, Runtime, RuntimeHandle, RuntimeInitArgs, UserAttentionType, UserEvent,
    WebviewDispatch, WindowDispatch, WindowEventId,
};

#[cfg(target_os = "macos")]
use tauri_utils::TitleBarStyle;
use tauri_utils::{config::WindowConfig, Theme};
use url::Url;

use std::{
    collections::HashMap,
    fmt,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread::{self, ThreadId},
};

enum Message {
    Task(Box<dyn FnOnce() + Send>),
    CloseWindow(WindowId),
    DestroyWindow(WindowId),
    Exit(i32),
}

struct Webview;

struct Window {
    label: String,
    webviews: Vec<Webview>,
}

#[derive(Clone)]
pub struct RuntimeContext {
    is_running: Arc<AtomicBool>,
    main_thread: ThreadId,
    windows: Arc<Mutex<HashMap<WindowId, Window>>>,
    run_tx: Sender<Message>,
    next_window_id: Arc<AtomicU32>,
    next_webview_id: Arc<AtomicU32>,
    next_window_event_id: Arc<AtomicU32>,
}

impl RuntimeContext {
    fn send_message(&self, message: Message) -> Result<()> {
        // The cleanup of tauri at the end waits on the main thread for a task of its
        // own, after the loop stopped.
        let message = match message {
            Message::Task(task) if thread::current().id() == self.main_thread => {
                task();
                return Ok(());
            }
            other => other,
        };
        if self.is_running.load(Ordering::Relaxed) {
            self.run_tx.send(message).map_err(|_| Error::FailedToSendMessage)
        } else {
            match message {
                Message::Task(task) => task(),
                Message::Exit(code) => {
                    self.run_tx.send(Message::Exit(code)).map_err(|_| Error::FailedToSendMessage)?
                }
                Message::CloseWindow(id) | Message::DestroyWindow(id) => {
                    self.windows.lock().unwrap_or_else(|p| p.into_inner()).remove(&id);
                }
            }
            Ok(())
        }
    }

    fn next_window_id(&self) -> WindowId {
        self.next_window_id.fetch_add(1, Ordering::Relaxed).into()
    }

    fn next_webview_id(&self) -> u32 {
        self.next_webview_id.fetch_add(1, Ordering::Relaxed)
    }

    fn next_window_event_id(&self) -> WindowEventId {
        self.next_window_event_id.fetch_add(1, Ordering::Relaxed)
    }
}

impl fmt::Debug for RuntimeContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RuntimeContext").finish()
    }
}

#[derive(Debug, Clone)]
pub struct WindowlessRuntimeHandle {
    context: RuntimeContext,
}

impl<T: UserEvent> RuntimeHandle<T> for WindowlessRuntimeHandle {
    type Runtime = WindowlessRuntime;

    fn create_proxy(&self) -> EventProxy {
        EventProxy {}
    }

    #[cfg(target_os = "macos")]
    fn set_activation_policy(
        &self,
        activation_policy: tauri_runtime::ActivationPolicy,
    ) -> Result<()> {
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn set_dock_visibility(&self, visible: bool) -> Result<()> {
        Ok(())
    }

    fn request_exit(&self, code: i32) -> Result<()> {
        self.context.send_message(Message::Exit(code))
    }
    fn create_window<F: Fn(RawWindow<'_>) + Send + 'static>(
        &self,
        pending: PendingWindow<T, Self::Runtime>,
        _after_window_creation: Option<F>,
    ) -> Result<DetachedWindow<T, Self::Runtime>> {
        let id = self.context.next_window_id();

        let (webview_id, webviews) = if let Some(w) = &pending.webview {
            (Some(self.context.next_webview_id()), vec![Webview])
        } else {
            (None, Vec::new())
        };

        self.context
            .windows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id, Window { label: pending.label.clone(), webviews });

        let webview = webview_id.map(|id| DetachedWindowWebview {
            webview: DetachedWebview {
                label: pending.label.clone(),
                dispatcher: WindowlessWebview {
                    id,
                    context: self.context.clone(),
                    url: Arc::new(Mutex::new(pending.webview.unwrap().url)),
                    last_evaluated_script: Default::default(),
                },
            },
            use_https_scheme: false,
        });

        Ok(DetachedWindow {
            id,
            label: pending.label,
            dispatcher: WindowlessWindow { id, context: self.context.clone() },
            webview,
        })
    }

    fn create_webview(
        &self,
        window_id: WindowId,
        pending: PendingWebview<T, Self::Runtime>,
    ) -> Result<DetachedWebview<T, Self::Runtime>> {
        let id = self.context.next_webview_id();
        let webview = Webview;
        if let Some(w) =
            self.context.windows.lock().unwrap_or_else(|p| p.into_inner()).get_mut(&window_id)
        {
            w.webviews.push(webview);
        }

        Ok(DetachedWebview {
            label: pending.label,
            dispatcher: WindowlessWebview {
                id,
                context: self.context.clone(),
                last_evaluated_script: Default::default(),
                url: Arc::new(Mutex::new(pending.url)),
            },
        })
    }
    fn run_on_main_thread<F: FnOnce() + Send + 'static>(&self, f: F) -> Result<()> {
        self.context.send_message(Message::Task(Box::new(f)))
    }

    fn display_handle(
        &self,
    ) -> std::result::Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError>
    {
        Err(raw_window_handle::HandleError::Unavailable)
    }

    fn primary_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn monitor_from_point(&self, x: f64, y: f64) -> Result<Option<Monitor>> {
        Ok(None)
    }

    fn available_monitors(&self) -> Result<Vec<Monitor>> {
        Ok(Vec::new())
    }

    fn set_theme(&self, theme: Option<Theme>) {}
    #[cfg(target_os = "macos")]
    fn show(&self) -> Result<()> {
        Ok(())
    }
    #[cfg(target_os = "macos")]
    fn hide(&self) -> Result<()> {
        Ok(())
    }

    fn set_device_event_filter(&self, _: DeviceEventFilter) {
        // no-op
    }

    #[cfg(target_os = "macos")]
    fn fetch_data_store_identifiers<F: FnOnce(Vec<[u8; 16]>) + Send + 'static>(
        &self,
        cb: F,
    ) -> Result<()> {
        cb(Vec::new());
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn remove_data_store<F: FnOnce(Result<()>) + Send + 'static>(
        &self,
        uuid: [u8; 16],
        cb: F,
    ) -> Result<()> {
        cb(Ok(()));
        Ok(())
    }

    #[cfg(any(target_os = "macos", windows))]
    fn fetch_profile_identifiers<F: FnOnce(Vec<[u8; 16]>) + Send + 'static>(
        &self,
        data_directories: Vec<std::path::PathBuf>,
        cb: F,
    ) -> Result<()> {
        cb(Vec::new());
        Ok(())
    }

    #[cfg(any(target_os = "macos", windows))]
    fn remove_profile<F: FnOnce(Result<()>) + Send + 'static>(
        &self,
        data_directories: Vec<std::path::PathBuf>,
        profile_identifier: [u8; 16],
        cb: F,
    ) -> Result<()> {
        cb(Ok(()));
        Ok(())
    }

    fn cursor_position(&self) -> Result<PhysicalPosition<f64>> {
        Ok(PhysicalPosition::new(0.0, 0.0))
    }
}

#[derive(Debug, Clone)]
pub struct EventProxy {}

impl<T: UserEvent> EventLoopProxy<T> for EventProxy {
    fn send_event(&self, event: T) -> Result<()> {
        Ok(())
    }
}

#[derive(Debug)]
pub struct WindowlessRuntime {
    is_running: Arc<AtomicBool>,
    pub context: RuntimeContext,
    run_rx: Receiver<Message>,
}

impl WindowlessRuntime {
    fn init() -> Self {
        let is_running = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let context = RuntimeContext {
            is_running: is_running.clone(),
            main_thread: thread::current().id(),
            windows: Default::default(),
            run_tx: tx,
            next_window_id: Default::default(),
            next_webview_id: Default::default(),
            next_window_event_id: Default::default(),
        };
        Self { is_running, context, run_rx: rx }
    }
}

impl<T: UserEvent> Runtime<T> for WindowlessRuntime {
    type WindowDispatcher = WindowlessWindow;
    type WebviewDispatcher = WindowlessWebview;
    type Handle = WindowlessRuntimeHandle;
    type EventLoopProxy = EventProxy;

    fn new(_args: RuntimeInitArgs) -> Result<Self> {
        Ok(Self::init())
    }
    #[cfg(target_os = "linux")]
    fn new_any_thread(_args: RuntimeInitArgs) -> Result<Self> {
        Ok(Self::init())
    }

    fn create_proxy(&self) -> EventProxy {
        EventProxy {}
    }

    fn handle(&self) -> Self::Handle {
        WindowlessRuntimeHandle { context: self.context.clone() }
    }

    fn create_window<F: Fn(RawWindow<'_>) + Send + 'static>(
        &self,
        pending: PendingWindow<T, Self>,
        _after_window_creation: Option<F>,
    ) -> Result<DetachedWindow<T, Self>> {
        let id = self.context.next_window_id();

        let (webview_id, webviews) = if let Some(w) = &pending.webview {
            (Some(self.context.next_webview_id()), vec![Webview])
        } else {
            (None, Vec::new())
        };

        self.context
            .windows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id, Window { label: pending.label.clone(), webviews });

        let webview = webview_id.map(|id| DetachedWindowWebview {
            webview: DetachedWebview {
                label: pending.label.clone(),
                dispatcher: WindowlessWebview {
                    id,
                    context: self.context.clone(),
                    url: Arc::new(Mutex::new(pending.webview.unwrap().url)),
                    last_evaluated_script: Default::default(),
                },
            },
            use_https_scheme: false,
        });

        Ok(DetachedWindow {
            id,
            label: pending.label,
            dispatcher: WindowlessWindow { id, context: self.context.clone() },
            webview,
        })
    }

    fn create_webview(
        &self,
        window_id: WindowId,
        pending: PendingWebview<T, Self>,
    ) -> Result<DetachedWebview<T, Self>> {
        let id = self.context.next_webview_id();
        let webview = Webview;
        if let Some(w) =
            self.context.windows.lock().unwrap_or_else(|p| p.into_inner()).get_mut(&window_id)
        {
            w.webviews.push(webview);
        }

        Ok(DetachedWebview {
            label: pending.label,
            dispatcher: WindowlessWebview {
                id,
                context: self.context.clone(),
                last_evaluated_script: Default::default(),
                url: Arc::new(Mutex::new(pending.url)),
            },
        })
    }

    fn primary_monitor(&self) -> Option<Monitor> {
        None
    }

    fn monitor_from_point(&self, x: f64, y: f64) -> Option<Monitor> {
        None
    }

    fn available_monitors(&self) -> Vec<Monitor> {
        Vec::new()
    }

    fn set_theme(&self, theme: Option<Theme>) {}

    #[cfg(target_os = "macos")]
    fn set_activation_policy(&mut self, activation_policy: tauri_runtime::ActivationPolicy) {}

    #[cfg(target_os = "macos")]
    fn set_activate_ignoring_other_apps(&mut self, ignore: bool) {}

    #[cfg(target_os = "macos")]
    fn set_dock_visibility(&mut self, visible: bool) {}

    #[cfg(target_os = "macos")]
    fn show(&self) {}

    #[cfg(target_os = "macos")]
    fn hide(&self) {}

    fn set_device_event_filter(&mut self, filter: DeviceEventFilter) {}
    fn run_iteration<F: FnMut(RunEvent<T>)>(&mut self, callback: F) {}

    fn run_return<F: FnMut(RunEvent<T>) + 'static>(self, callback: F) -> i32 {
        self.run(callback);

        0
    }

    fn run<F: FnMut(RunEvent<T>) + 'static>(self, mut callback: F) {
        self.is_running.store(true, Ordering::Relaxed);
        callback(RunEvent::Ready);

        loop {
            if let Ok(m) = self.run_rx.recv() {
                match m {
                    Message::Task(p) => p(),
                    Message::Exit(_) => break,
                    Message::CloseWindow(id) => {
                        let label = self
                            .context
                            .windows
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .get(&id)
                            .map(|w| w.label.clone());
                        if let Some(label) = label {
                            let (tx, rx) = channel();
                            callback(RunEvent::WindowEvent {
                                label,
                                event: WindowEvent::CloseRequested { signal_tx: tx },
                            });

                            let should_prevent = matches!(rx.try_recv(), Ok(true));
                            if !should_prevent {
                                self.context
                                    .windows
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .remove(&id);

                                let is_empty = self
                                    .context
                                    .windows
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .is_empty();
                                if is_empty {
                                    let (tx, rx) = channel();
                                    callback(RunEvent::ExitRequested { code: None, tx });

                                    let recv = rx.try_recv();
                                    let should_prevent =
                                        matches!(recv, Ok(ExitRequestedEventAction::Prevent));

                                    if !should_prevent {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    Message::DestroyWindow(id) => {
                        let removed = self
                            .context
                            .windows
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .remove(&id)
                            .is_some();
                        if removed {
                            let is_empty = self
                                .context
                                .windows
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .is_empty();
                            if is_empty {
                                let (tx, rx) = channel();
                                callback(RunEvent::ExitRequested { code: None, tx });

                                let recv = rx.try_recv();
                                let should_prevent =
                                    matches!(recv, Ok(ExitRequestedEventAction::Prevent));

                                if !should_prevent {
                                    break;
                                }
                            }
                        }
                    }
                }
            }

            callback(RunEvent::MainEventsCleared);
        }

        callback(RunEvent::Exit);
    }

    fn cursor_position(&self) -> Result<PhysicalPosition<f64>> {
        Ok(PhysicalPosition::new(0.0, 0.0))
    }
}
