//! The windows of the windowless runtime. Each one is a label and no more.

// Copyright 2019-2024 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

#![allow(unused_variables)]

use super::*;

#[derive(Debug, Clone)]
pub struct WindowlessWebview {
    /// Only the `Debug` text shows it.
    #[allow(dead_code)]
    pub(super) id: u32,
    pub(super) context: RuntimeContext,
    pub(super) url: Arc<Mutex<String>>,
    pub(super) last_evaluated_script: Arc<Mutex<Option<String>>>,
}

impl WindowlessWebview {
    pub fn last_evaluated_script(&self) -> Option<String> {
        self.last_evaluated_script.lock().unwrap().clone()
    }
}

#[derive(Debug, Clone)]
pub struct WindowlessWindow {
    pub(super) id: WindowId,
    pub(super) context: RuntimeContext,
}

#[derive(Debug, Clone)]
pub struct WindowlessBuilder {}

impl WindowBuilderBase for WindowlessBuilder {}

impl WindowBuilder for WindowlessBuilder {
    fn new() -> Self {
        Self {}
    }

    fn with_config(config: &WindowConfig) -> Self {
        Self {}
    }

    fn center(self) -> Self {
        self
    }

    fn position(self, x: f64, y: f64) -> Self {
        self
    }

    fn inner_size(self, min_width: f64, min_height: f64) -> Self {
        self
    }

    fn min_inner_size(self, min_width: f64, min_height: f64) -> Self {
        self
    }

    fn max_inner_size(self, max_width: f64, max_height: f64) -> Self {
        self
    }

    fn inner_size_constraints(
        self,
        constraints: tauri_runtime::window::WindowSizeConstraints,
    ) -> Self {
        self
    }

    fn prevent_overflow(self) -> Self {
        self
    }

    fn prevent_overflow_with_margin(self, margin: tauri_runtime::dpi::Size) -> Self {
        self
    }

    fn resizable(self, resizable: bool) -> Self {
        self
    }

    fn maximizable(self, resizable: bool) -> Self {
        self
    }

    fn minimizable(self, resizable: bool) -> Self {
        self
    }

    fn closable(self, resizable: bool) -> Self {
        self
    }

    fn title<S: Into<String>>(self, title: S) -> Self {
        self
    }

    fn fullscreen(self, fullscreen: bool) -> Self {
        self
    }

    fn focused(self, focused: bool) -> Self {
        self
    }

    fn focusable(self, focusable: bool) -> Self {
        self
    }

    fn maximized(self, maximized: bool) -> Self {
        self
    }

    fn visible(self, visible: bool) -> Self {
        self
    }
    fn transparent(self, transparent: bool) -> Self {
        self
    }

    fn decorations(self, decorations: bool) -> Self {
        self
    }

    fn always_on_bottom(self, always_on_bottom: bool) -> Self {
        self
    }

    fn always_on_top(self, always_on_top: bool) -> Self {
        self
    }

    fn visible_on_all_workspaces(self, visible_on_all_workspaces: bool) -> Self {
        self
    }

    fn content_protected(self, protected: bool) -> Self {
        self
    }

    fn icon(self, icon: Icon<'_>) -> Result<Self> {
        Ok(self)
    }

    fn skip_taskbar(self, skip: bool) -> Self {
        self
    }

    fn window_classname<S: Into<String>>(self, classname: S) -> Self {
        self
    }

    fn no_redirection_bitmap(self, enable: bool) -> Self {
        self
    }

    fn shadow(self, enable: bool) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn parent(self, parent: *mut std::ffi::c_void) -> Self {
        self
    }

    #[cfg(target_os = "linux")]
    fn transient_for(self, parent: &impl gtk::glib::IsA<gtk::Window>) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn title_bar_style(self, style: TitleBarStyle) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn traffic_light_position<P: Into<Position>>(self, position: P) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn hidden_title(self, transparent: bool) -> Self {
        self
    }

    #[cfg(target_os = "macos")]
    fn tabbing_identifier(self, identifier: &str) -> Self {
        self
    }

    fn theme(self, theme: Option<Theme>) -> Self {
        self
    }

    fn has_icon(&self) -> bool {
        false
    }

    fn get_theme(&self) -> Option<Theme> {
        None
    }

    fn background_color(self, _color: tauri_utils::config::Color) -> Self {
        self
    }
}

impl<T: UserEvent> WebviewDispatch<T> for WindowlessWebview {
    type Runtime = WindowlessRuntime;

    fn run_on_main_thread<F: FnOnce() + Send + 'static>(&self, f: F) -> Result<()> {
        self.context.send_message(Message::Task(Box::new(f)))
    }

    fn on_webview_event<F: Fn(&tauri_runtime::window::WebviewEvent) + Send + 'static>(
        &self,
        f: F,
    ) -> tauri_runtime::WebviewEventId {
        self.context.next_window_event_id()
    }

    fn with_webview<F: FnOnce(Box<dyn std::any::Any>) + Send + 'static>(&self, f: F) -> Result<()> {
        Ok(())
    }
    // The trait has these three in a debug build alone.
    #[cfg(debug_assertions)]
    fn open_devtools(&self) {}
    #[cfg(debug_assertions)]
    fn close_devtools(&self) {}
    #[cfg(debug_assertions)]
    fn is_devtools_open(&self) -> Result<bool> {
        Ok(false)
    }

    fn set_zoom(&self, scale_factor: f64) -> Result<()> {
        Ok(())
    }

    fn eval_script<S: Into<String>>(&self, script: S) -> Result<()> {
        self.last_evaluated_script.lock().unwrap().replace(script.into());
        Ok(())
    }

    fn eval_script_with_callback<S: Into<String>>(
        &self,
        script: S,
        callback: impl Fn(String) + Send + 'static,
    ) -> Result<()> {
        self.last_evaluated_script.lock().unwrap().replace(script.into());
        Ok(())
    }

    fn url(&self) -> Result<String> {
        Ok(self.url.lock().unwrap().clone())
    }

    fn bounds(&self) -> Result<tauri_runtime::dpi::Rect> {
        Ok(tauri_runtime::dpi::Rect::default())
    }

    fn position(&self) -> Result<PhysicalPosition<i32>> {
        Ok(PhysicalPosition { x: 0, y: 0 })
    }

    fn size(&self) -> Result<PhysicalSize<u32>> {
        Ok(PhysicalSize { width: 0, height: 0 })
    }

    fn navigate(&self, url: Url) -> Result<()> {
        *self.url.lock().unwrap() = url.to_string();
        Ok(())
    }

    fn reload(&self) -> Result<()> {
        Ok(())
    }

    fn print(&self) -> Result<()> {
        Ok(())
    }

    fn close(&self) -> Result<()> {
        Ok(())
    }

    fn set_bounds(&self, bounds: tauri_runtime::dpi::Rect) -> Result<()> {
        Ok(())
    }

    fn set_size(&self, _size: Size) -> Result<()> {
        Ok(())
    }

    fn set_position(&self, _position: Position) -> Result<()> {
        Ok(())
    }

    fn set_focus(&self) -> Result<()> {
        Ok(())
    }

    fn reparent(&self, window_id: WindowId) -> Result<()> {
        Ok(())
    }

    fn cookies(&self) -> Result<Vec<tauri_runtime::Cookie<'static>>> {
        Ok(Vec::new())
    }

    fn cookies_for_url(&self, url: Url) -> Result<Vec<tauri_runtime::Cookie<'static>>> {
        Ok(Vec::new())
    }

    fn set_cookie(&self, cookie: tauri_runtime::Cookie<'_>) -> Result<()> {
        Ok(())
    }

    fn delete_cookie(&self, cookie: tauri_runtime::Cookie<'_>) -> Result<()> {
        Ok(())
    }

    fn set_auto_resize(&self, auto_resize: bool) -> Result<()> {
        Ok(())
    }

    fn clear_all_browsing_data(&self) -> Result<()> {
        Ok(())
    }

    fn hide(&self) -> Result<()> {
        Ok(())
    }

    fn show(&self) -> Result<()> {
        Ok(())
    }

    fn set_background_color(&self, color: Option<tauri_utils::config::Color>) -> Result<()> {
        Ok(())
    }
}

impl<T: UserEvent> WindowDispatch<T> for WindowlessWindow {
    type Runtime = WindowlessRuntime;

    type WindowBuilder = WindowlessBuilder;

    fn run_on_main_thread<F: FnOnce() + Send + 'static>(&self, f: F) -> Result<()> {
        self.context.send_message(Message::Task(Box::new(f)))
    }

    fn on_window_event<F: Fn(&WindowEvent) + Send + 'static>(&self, f: F) -> WindowEventId {
        self.context.next_window_event_id()
    }

    fn scale_factor(&self) -> Result<f64> {
        Ok(1.0)
    }

    fn inner_position(&self) -> Result<PhysicalPosition<i32>> {
        Ok(PhysicalPosition { x: 0, y: 0 })
    }

    fn outer_position(&self) -> Result<PhysicalPosition<i32>> {
        Ok(PhysicalPosition { x: 0, y: 0 })
    }

    fn inner_size(&self) -> Result<PhysicalSize<u32>> {
        Ok(PhysicalSize { width: 0, height: 0 })
    }

    fn outer_size(&self) -> Result<PhysicalSize<u32>> {
        Ok(PhysicalSize { width: 0, height: 0 })
    }

    fn is_fullscreen(&self) -> Result<bool> {
        Ok(false)
    }

    fn is_minimized(&self) -> Result<bool> {
        Ok(false)
    }

    fn is_maximized(&self) -> Result<bool> {
        Ok(false)
    }

    fn is_focused(&self) -> Result<bool> {
        Ok(false)
    }

    fn is_decorated(&self) -> Result<bool> {
        Ok(false)
    }

    fn is_resizable(&self) -> Result<bool> {
        Ok(false)
    }

    fn is_maximizable(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_minimizable(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_closable(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_visible(&self) -> Result<bool> {
        Ok(true)
    }

    fn title(&self) -> Result<String> {
        Ok(String::new())
    }

    fn current_monitor(&self) -> Result<Option<Monitor>> {
        Ok(None)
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

    fn theme(&self) -> Result<Theme> {
        Ok(Theme::Light)
    }

    #[cfg(target_os = "linux")]
    fn gtk_window(&self) -> Result<gtk::ApplicationWindow> {
        Err(Error::FailedToSendMessage)
    }

    #[cfg(target_os = "linux")]
    fn default_vbox(&self) -> Result<gtk::Box> {
        Err(Error::FailedToSendMessage)
    }

    fn window_handle(
        &self,
    ) -> std::result::Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError>
    {
        Err(raw_window_handle::HandleError::Unavailable)
    }

    fn center(&self) -> Result<()> {
        Ok(())
    }

    fn request_user_attention(&self, request_type: Option<UserAttentionType>) -> Result<()> {
        Ok(())
    }

    fn create_window<F: Fn(RawWindow<'_>) + Send + 'static>(
        &mut self,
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
        &mut self,
        pending: PendingWebview<T, Self::Runtime>,
    ) -> Result<DetachedWebview<T, Self::Runtime>> {
        let id = self.context.next_webview_id();
        let webview = Webview;
        if let Some(w) =
            self.context.windows.lock().unwrap_or_else(|p| p.into_inner()).get_mut(&self.id)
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

    fn set_resizable(&self, resizable: bool) -> Result<()> {
        Ok(())
    }

    fn set_maximizable(&self, maximizable: bool) -> Result<()> {
        Ok(())
    }

    fn set_minimizable(&self, minimizable: bool) -> Result<()> {
        Ok(())
    }

    fn set_closable(&self, closable: bool) -> Result<()> {
        Ok(())
    }

    fn set_title<S: Into<String>>(&self, title: S) -> Result<()> {
        Ok(())
    }

    fn maximize(&self) -> Result<()> {
        Ok(())
    }

    fn unmaximize(&self) -> Result<()> {
        Ok(())
    }

    fn minimize(&self) -> Result<()> {
        Ok(())
    }

    fn unminimize(&self) -> Result<()> {
        Ok(())
    }

    fn show(&self) -> Result<()> {
        Ok(())
    }

    fn hide(&self) -> Result<()> {
        Ok(())
    }

    fn close(&self) -> Result<()> {
        self.context.send_message(Message::CloseWindow(self.id))?;
        Ok(())
    }

    fn destroy(&self) -> Result<()> {
        self.context.send_message(Message::DestroyWindow(self.id))?;
        Ok(())
    }

    fn set_decorations(&self, decorations: bool) -> Result<()> {
        Ok(())
    }

    fn set_shadow(&self, shadow: bool) -> Result<()> {
        Ok(())
    }

    fn set_always_on_bottom(&self, always_on_bottom: bool) -> Result<()> {
        Ok(())
    }

    fn set_always_on_top(&self, always_on_top: bool) -> Result<()> {
        Ok(())
    }

    fn set_visible_on_all_workspaces(&self, visible_on_all_workspaces: bool) -> Result<()> {
        Ok(())
    }

    fn set_content_protected(&self, protected: bool) -> Result<()> {
        Ok(())
    }

    fn set_size(&self, size: Size) -> Result<()> {
        Ok(())
    }

    fn set_min_size(&self, size: Option<Size>) -> Result<()> {
        Ok(())
    }

    fn set_max_size(&self, size: Option<Size>) -> Result<()> {
        Ok(())
    }

    fn set_position(&self, position: Position) -> Result<()> {
        Ok(())
    }

    fn set_fullscreen(&self, fullscreen: bool) -> Result<()> {
        Ok(())
    }

    fn set_fullscreen_on_monitor(&self, position: PhysicalPosition<f64>) -> Result<()> {
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn set_simple_fullscreen(&self, enable: bool) -> Result<()> {
        Ok(())
    }

    fn set_focus(&self) -> Result<()> {
        Ok(())
    }

    fn set_focusable(&self, focusable: bool) -> Result<()> {
        Ok(())
    }

    fn set_icon(&self, icon: Icon<'_>) -> Result<()> {
        Ok(())
    }

    fn set_skip_taskbar(&self, skip: bool) -> Result<()> {
        Ok(())
    }

    fn set_cursor_grab(&self, grab: bool) -> Result<()> {
        Ok(())
    }

    fn set_cursor_visible(&self, visible: bool) -> Result<()> {
        Ok(())
    }

    fn set_cursor_icon(&self, icon: CursorIcon) -> Result<()> {
        Ok(())
    }

    fn set_cursor_position<Pos: Into<Position>>(&self, position: Pos) -> Result<()> {
        Ok(())
    }

    fn set_ignore_cursor_events(&self, ignore: bool) -> Result<()> {
        Ok(())
    }

    fn start_dragging(&self) -> Result<()> {
        Ok(())
    }

    fn start_resize_dragging(&self, direction: tauri_runtime::ResizeDirection) -> Result<()> {
        Ok(())
    }

    fn set_progress_bar(&self, progress_state: ProgressBarState) -> Result<()> {
        Ok(())
    }

    fn set_badge_count(&self, count: Option<i64>, desktop_filename: Option<String>) -> Result<()> {
        Ok(())
    }

    fn set_badge_label(&self, label: Option<String>) -> Result<()> {
        Ok(())
    }

    fn set_overlay_icon(&self, icon: Option<Icon<'_>>) -> Result<()> {
        Ok(())
    }

    fn set_title_bar_style(&self, style: tauri_utils::TitleBarStyle) -> Result<()> {
        Ok(())
    }

    fn set_traffic_light_position(&self, position: Position) -> Result<()> {
        Ok(())
    }

    fn set_size_constraints(
        &self,
        constraints: tauri_runtime::window::WindowSizeConstraints,
    ) -> Result<()> {
        Ok(())
    }

    fn set_theme(&self, theme: Option<Theme>) -> Result<()> {
        Ok(())
    }

    fn set_enabled(&self, enabled: bool) -> Result<()> {
        Ok(())
    }

    fn is_enabled(&self) -> Result<bool> {
        Ok(true)
    }

    fn is_always_on_top(&self) -> Result<bool> {
        Ok(false)
    }

    fn set_background_color(&self, color: Option<tauri_utils::config::Color>) -> Result<()> {
        Ok(())
    }
}
