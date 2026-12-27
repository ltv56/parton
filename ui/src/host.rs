use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::Instant;

use parton::{FrameTimer, Surface};
use windows::Win32::Foundation::{HANDLE, HWND, POINT, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::ID2D1DCRenderTarget;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, HDC, InvalidateRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VIRTUAL_KEY, VK_0, VK_9, VK_A, VK_C, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_F1, VK_F24,
    VK_HOME, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP, VK_V, VK_X, VK_Y, VK_Z,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClientRect, IsChild, IsIconic, IsWindowVisible, IsZoomed, MSG,
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_NOREMOVE, PM_REMOVE, PeekMessageW,
    PostQuitMessage, QS_ALLINPUT, RegisterWindowMessageW, SWP_NOACTIVATE, SWP_NOZORDER,
    SetWindowPos, TranslateMessage, WM_CAPTURECHANGED, WM_CHAR, WM_DPICHANGED,
    WM_DPICHANGED_AFTERPARENT, WM_ERASEBKGND, WM_GETOBJECT, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_QUIT, WM_SETFOCUS,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSCOLORCHANGE,
};
use windows::core::{BOOL, Error, Result, w};

use crate::{Accessibility, Area, FieldEvent, Fields, Item, Key, Menus, Theme, Ui};

/// Runs a [`Ui`] in a window of yours, with its text fields, menus and accessibility.
///
/// You make the window and keep the loop. Hand your window procedure's messages to [`message`](Self::message), and ask
/// [`next_event`](Self::next_event) for what the user did. After every event, [`show`](Self::show) what there is now.
///
/// Destroy the window before you drop it.
///
/// ```no_run
/// use std::cell::RefCell;
/// use std::rc::Rc;
///
/// use parton_ui::{Button, Event, Group, Host, Label};
/// use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
/// use windows::Win32::UI::WindowsAndMessaging::{DefWindowProcW, PostQuitMessage, WM_DESTROY};
///
/// thread_local! {
///     static HOST: RefCell<Option<Rc<Host<Id>>>> = const { RefCell::new(None) };
/// }
///
/// #[derive(Clone, PartialEq)]
/// enum Id {
///     Add,
/// }
///
/// /// Call it after you made the window and before you show it.
/// fn run(hwnd: HWND) -> windows::core::Result<()> {
///     let host = Rc::new(Host::new(hwnd.0)?);
///     HOST.set(Some(host.clone()));
///     let mut count = 0;
///     loop {
///         host.show(|_| {
///             Group::row()
///                 .padding(20.0)
///                 .with(Label::new(format!("{count} so far")).fill())
///                 .with(Button::new(Id::Add, "Add"))
///         });
///         match host.next_event()? {
///             Some(Event::Clicked(Id::Add)) => count += 1,
///             Some(_) => {}
///             None => return Ok(()),
///         }
///     }
/// }
///
/// unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
///     let host = HOST.with_borrow(Clone::clone);
///     if let Some(answer) = host.and_then(|host| unsafe { host.message(msg, w.0, l.0) }) {
///         return LRESULT(answer);
///     }
///     if msg == WM_DESTROY {
///         unsafe { PostQuitMessage(0) };
///     }
///     unsafe { DefWindowProcW(hwnd, msg, w, l) }
/// }
/// ```
///
/// Without it you can do the same with [`Ui`], [`Fields`], [`Menus`] and [`Accessibility`], for a window that also
/// has other things in it.
pub struct Host<Id> {
    hwnd: HWND,
    /// A screen reader wants to use a control.
    asked: u32,
    timer: FrameTimer,
    /// The frame that the loop waits for. It stays when a message comes first.
    frame: Cell<Option<HANDLE>>,
    theme: RefCell<Box<dyn Fn() -> Theme>>,
    parts: RefCell<Parts<Id>>,
    events: RefCell<VecDeque<Event<Id>>>,
    /// The app knows that a list needs more rows. Without this, an app that shows nothing would never sleep.
    asked_for_rows: Cell<bool>,
    /// Why the window could not be drawn. The window procedure has nobody to tell.
    failed: Cell<Option<Error>>,
}

/// Windows may call the window procedure from inside any call that sends a message. So none of those while this is
/// borrowed.
struct Parts<Id> {
    surface: Surface,
    ui: Ui<Id>,
    accessibility: Accessibility,
    fields: Fields<Id>,
    menus: Menus<Id>,
}

/// What the user did. After each of them, call [`Host::show`].
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Event<Id> {
    /// A button, a switch, a box or a choice. Also the space bar or Enter in a list, and letting go of a slider.
    Clicked(Id),
    /// A slider moved. While it is pulled, you get this once a frame.
    Value(Id, f64),
    /// Another row of a list or a menu was chosen.
    Row(Id, usize),
    /// The text of a field changed. Ask [`Host::text`].
    Typed(Id),
    /// Enter in a field.
    Entered(Id),
    /// A key that no control here wants, by its virtual-key code. A field that the user writes in keeps those for
    /// writing, and gives away the function keys and what goes with Ctrl. `GetKeyState` tells whether Ctrl and Shift
    /// are down. Tab always moves the focus.
    Key(u16),
    /// Nothing for you to do but [`Host::show`]: a list scrolled to rows that it does not have yet, or there is
    /// another theme.
    Show,
}

impl<Id: Clone + PartialEq> Host<Id> {
    /// `hwnd` is your window, on this thread. Call it before the window is visible.
    ///
    /// It looks like the rest of Windows, until you call [`set_theme`](Self::set_theme).
    pub fn new(hwnd: *mut c_void) -> Result<Self> {
        let window = HWND(hwnd);
        // SAFETY: it only asks. The name outlives the call.
        let (dpi, asked) = unsafe {
            (
                GetDpiForWindow(window),
                RegisterWindowMessageW(w!("parton-ui: use a control")),
            )
        };
        let host = Self {
            hwnd: window,
            asked,
            timer: FrameTimer::new()?,
            frame: Cell::new(None),
            theme: RefCell::new(Box::new(Theme::system)),
            parts: RefCell::new(Parts {
                surface: Surface::new(dpi as f32)?,
                ui: Ui::new(Theme::system()),
                accessibility: Accessibility::new(hwnd, asked),
                fields: Fields::new(hwnd),
                menus: Menus::new(hwnd),
            }),
            events: RefCell::default(),
            asked_for_rows: Cell::new(false),
            failed: Cell::new(None),
        };
        host.fit();
        host.title_bar();
        Ok(host)
    }

    /// `theme` is asked now, and again when the user changes the colours of Windows.
    pub fn set_theme(&self, theme: impl Fn() -> Theme + 'static) {
        *self.theme.borrow_mut() = Box::new(theme);
        self.new_theme();
    }

    /// Says what is in the window now. The [`Ui`] is for [`Ui::list`].
    pub fn show<T: Into<Item<Id>>>(&self, content: impl FnOnce(&Ui<Id>) -> T) {
        self.asked_for_rows.set(false);
        let content = content(&self.parts.borrow().ui);
        self.parts.borrow_mut().ui.show(content, Instant::now());
    }

    /// Where a control was shown the last time. In units of 1/96 inch, from the top left corner of the window.
    pub fn area(&self, id: &Id) -> Option<Area> {
        self.parts.borrow().ui.area(id)
    }

    /// The text of a field. Empty when there is no such field.
    pub fn text(&self, id: &Id) -> String {
        self.parts.borrow().fields.text(id)
    }

    /// Also for a field that [`show`](Self::show) gets next. It is no [`Event::Typed`].
    pub fn set_text(&self, id: &Id, text: &str) {
        self.parts.borrow_mut().fields.set_text(id, text);
    }

    /// Puts the focus on a control that is shown, as if the user went there with the Tab key.
    pub fn focus(&self, id: &Id) {
        self.parts.borrow_mut().ui.go_to(id);
    }

    /// Call it first in your window procedure, and return what it gives. For None, go on as if it was not there.
    ///
    /// # Safety
    ///
    /// The three have to come from Windows, for the window that this was made for.
    pub unsafe fn message(&self, msg: u32, wparam: usize, lparam: isize) -> Option<isize> {
        match msg {
            WM_PAINT => self.paint(),
            // every frame covers the whole window
            WM_ERASEBKGND => return Some(1),
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED => {
                self.mouse(msg, lparam);
            }
            WM_MOUSEWHEEL => self.wheel(wparam, lparam),
            WM_KEYDOWN => {
                let repeated = lparam & 1 << 30 != 0;
                let key = VIRTUAL_KEY(wparam as u16);
                if self.key(key, repeated) {
                    return Some(0);
                }
                // these only go with others
                if !matches!(key, VK_CONTROL | VK_SHIFT | VK_MENU) {
                    // an arrow key may have come just before
                    self.take_new();
                    self.tell(Event::Key(key.0));
                }
                return None;
            }
            WM_CHAR => {
                let letter = char::from_u32(wparam as u32)?;
                let mut parts = self.parts.borrow_mut();
                return parts.ui.letter(letter, Instant::now()).then_some(0);
            }
            WM_GETOBJECT => {
                let answer = {
                    let Parts {
                        ui, accessibility, ..
                    } = &mut *self.parts.borrow_mut();
                    accessibility.answer(ui, wparam, lparam)
                };
                return answer.map(|answer| answer.send());
            }
            WM_DPICHANGED => {
                // SAFETY: Windows gives a rectangle with this message, says the caller.
                let suggested = unsafe { *(lparam as *const RECT) };
                self.new_dpi((wparam & 0xFFFF) as f32, suggested);
            }
            // Instead of the one above, for a window inside of another one. Its size is up to the app.
            WM_DPICHANGED_AFTERPARENT => {
                self.set_dpi(self.scale() * 96.0);
                self.redraw(None);
                return None;
            }
            _ if msg == self.asked => {
                let now = Instant::now();
                let id = self.parts.borrow_mut().ui.asked(wparam, lparam, now);
                self.clicked(id);
            }
            // the app may want to hear about these too
            WM_SETFOCUS | WM_KILLFOCUS => {
                self.parts.borrow_mut().ui.set_active(msg == WM_SETFOCUS);
                return None;
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                self.new_theme();
                return None;
            }
            WM_SIZE => {
                self.fit();
                self.redraw(None);
                return None;
            }
            _ => return None,
        }
        Some(0)
    }

    /// Waits until the user does something, and draws in the meantime. None once the app quits, with
    /// `PostQuitMessage`.
    ///
    /// It gives out the messages of all windows of this thread. An error means that something could not be drawn. You
    /// can go on after it.
    pub fn next_event(&self) -> Result<Option<Event<Id>>> {
        loop {
            let mut message = MSG::default();
            // One event at a time, and the app shows what came of it before the next message.
            while self.events.borrow().is_empty() && !self.is_text_due() {
                // SAFETY: the message is there for each of the calls.
                unsafe {
                    if !PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                        break;
                    }
                    if message.message == WM_QUIT {
                        self.take_new();
                        if self.events.borrow().is_empty() {
                            return Ok(None);
                        }
                        // the app hears of the last change first
                        PostQuitMessage(message.wParam.0 as i32);
                        break;
                    }
                    if let Some(key) = self.key_from_field(&message) {
                        // the text before it comes first
                        let settled = self.settle();
                        self.tell(Event::Key(key));
                        settled?;
                        break;
                    }
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
            if self.events.borrow().is_empty() {
                self.settle()?;
            }
            if let Some(error) = self.failed.take() {
                return Err(error);
            }
            let event = self.events.borrow_mut().pop_front();
            if event.is_some() {
                return Ok(event);
            }
            self.wait()?;
        }
    }

    /// Whether the fields have to be looked at before the next message. It can close the window, and a new text is gone
    /// then.
    fn is_text_due(&self) -> bool {
        {
            let Parts { ui, fields, .. } = &*self.parts.borrow();
            if fields.is_due(ui) {
                return true;
            }
            if !fields.heard_something() {
                return false;
            }
        }
        let mut next = MSG::default();
        // SAFETY: the message is there for the call, and stays in the queue.
        let more = unsafe { PeekMessageW(&mut next, None, 0, 0, PM_NOREMOVE) }.as_bool();
        // SAFETY: it only asks.
        !(more && unsafe { IsChild(self.hwnd, next.hwnd) }.as_bool())
    }

    /// After the messages and not after each of them: a mouse sends many while it moves a slider.
    fn settle(&self) -> Result<()> {
        let changes = {
            let Parts { ui, menus, .. } = &mut *self.parts.borrow_mut();
            menus.update(ui, Instant::now())
        };
        if let Some(changes) = changes {
            changes.apply()?;
        }
        self.take_new();
        self.place_fields();
        while let Some((id, event)) = { self.parts.borrow_mut().fields.event() } {
            self.tell(match event {
                FieldEvent::Changed => Event::Typed(id),
                FieldEvent::Entered => Event::Entered(id),
            });
        }
        let events = {
            let Parts {
                ui, accessibility, ..
            } = &mut *self.parts.borrow_mut();
            accessibility.update(ui)
        };
        if let Some(events) = events {
            events.raise();
        }
        Ok(())
    }

    /// Until there is a message, or it is time for the next frame.
    fn wait(&self) -> Result<()> {
        let (wait, wants_rows, wants_frame) = {
            let Parts { ui, menus, .. } = &mut *self.parts.borrow_mut();
            let wait = ui.tick(Instant::now());
            (
                wait,
                ui.wants_rows(),
                ui.needs_frame() || menus.needs_frame(),
            )
        };
        if wants_rows && !self.asked_for_rows.replace(true) {
            self.tell(Event::Show);
            return Ok(());
        }
        // Nobody sees a minimized window, and it gets no WM_PAINT.
        // SAFETY: they only ask.
        let seen =
            unsafe { IsWindowVisible(self.hwnd).as_bool() && !IsIconic(self.hwnd).as_bool() };
        // Rounded up, or it would ask a few times just before.
        let wait = wait.filter(|_| seen);
        let wait = wait.map_or(u32::MAX, |wait| wait.as_millis() as u32 + 1);
        if seen && wants_frame && self.frame.get().is_none() {
            self.frame.set(Some(HANDLE(self.timer.next_frame()?)));
        }
        let frame = self.frame.get();
        // SAFETY: the handle belongs to `timer`, which is there for as long as this is.
        let woken = unsafe {
            MsgWaitForMultipleObjectsEx(
                Some(frame.as_slice()),
                wait,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            )
        };
        if frame.is_some() && woken == WAIT_OBJECT_0 {
            self.frame.set(None);
            let stale = self.parts.borrow().ui.stale(self.scale());
            if stale.is_some() {
                self.redraw(stale);
            }
        }
        Ok(())
    }

    fn tell(&self, event: Event<Id>) {
        self.events.borrow_mut().push_back(event);
    }

    /// What the user moved or chose since the last time.
    fn take_new(&self) {
        let (value, row) = {
            let ui = &mut self.parts.borrow_mut().ui;
            (ui.new_value(), ui.new_row())
        };
        if let Some((id, value)) = value {
            self.tell(Event::Value(id, value));
        }
        if let Some((id, row)) = row {
            self.tell(Event::Row(id, row));
        }
    }

    fn clicked(&self, id: Option<Id>) {
        if let Some(id) = id {
            // the click may be for a row that was chosen just before
            self.take_new();
            self.tell(Event::Clicked(id));
        }
    }

    fn scale(&self) -> f32 {
        // SAFETY: a window that is gone gives 0.
        unsafe { GetDpiForWindow(self.hwnd) }.max(1) as f32 / 96.0
    }

    /// None for the whole window.
    fn redraw(&self, part: Option<[i32; 4]>) {
        let part = part.map(|[left, top, right, bottom]| RECT {
            left,
            top,
            right,
            bottom,
        });
        let part = part.as_ref().map(std::ptr::from_ref);
        // SAFETY: the rectangle outlives the call. For a window that is gone it fails.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), part, false) };
    }

    fn paint(&self) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: the window is ours, and EndPaint follows below.
        let hdc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        if let Err(error) = self.draw(hdc, ps.rcPaint) {
            self.failed.set(Some(error));
        }
        // SAFETY: it ends the BeginPaint above.
        let _ = unsafe { EndPaint(self.hwnd, &ps) };
        // The size may be new, and while the user drags the edge of the window the loop does not run.
        self.place_fields();
    }

    fn fit(&self) {
        let mut client = RECT::default();
        // SAFETY: the rectangle outlives the call. For a window that is gone it stays empty.
        let _ = unsafe { GetClientRect(self.hwnd, &mut client) };
        let scale = self.scale();
        let size = (client.right as f32 / scale, client.bottom as f32 / scale);
        self.parts.borrow_mut().ui.set_size(size, Instant::now());
    }

    fn draw(&self, hdc: HDC, part: RECT) -> Result<()> {
        // Here it can't be forgotten, and the same size again costs nothing.
        self.fit();
        let Parts { surface, ui, .. } = &*self.parts.borrow();
        if part.right <= part.left || part.bottom <= part.top {
            return Ok(());
        }
        let window = ui.theme().window;
        let background = D2D1_COLOR_F {
            r: window.red,
            g: window.green,
            b: window.blue,
            a: 1.0,
        };
        let part = [part.left, part.top, part.right, part.bottom];
        surface.draw_part(hdc.0, part, |frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            // SAFETY: the target is being drawn on, and the colour outlives the call.
            unsafe { target.Clear(Some(&background)) };
            ui.draw(frame, Instant::now())
        })
    }

    fn place_fields(&self) {
        let changes = {
            let Parts { ui, fields, .. } = &mut *self.parts.borrow_mut();
            fields.update(ui)
        };
        if let Some(changes) = changes {
            changes.apply();
        }
    }

    fn mouse(&self, msg: u32, lparam: isize) {
        let now = Instant::now();
        let scale = self.scale();
        let part = |shift: u32| f32::from((lparam >> shift) as i16) / scale;
        let at = (part(0), part(16));
        let ui = |change: &dyn Fn(&mut Ui<Id>)| change(&mut self.parts.borrow_mut().ui);
        match msg {
            WM_MOUSEMOVE => {
                ui(&|ui| {
                    ui.mouse_moved(Some(at), now);
                });
                // it has to be asked for again after every WM_MOUSELEAVE
                let mut leave = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: it outlives the call.
                let _ = unsafe { TrackMouseEvent(&mut leave) };
            }
            WM_MOUSELEAVE => ui(&|ui| {
                ui.mouse_moved(None, now);
            }),
            WM_LBUTTONDOWN => {
                let caught = self.parts.borrow_mut().ui.mouse_down(at, now);
                if caught {
                    // SAFETY: the window is ours.
                    unsafe { SetCapture(self.hwnd) };
                }
            }
            WM_LBUTTONUP => {
                let id = self.parts.borrow_mut().ui.mouse_up(at, now);
                // SAFETY: at worst there is nothing to release.
                let _ = unsafe { ReleaseCapture() };
                self.clicked(id);
            }
            _ => ui(&|ui| ui.mouse_lost(now)),
        }
    }

    fn wheel(&self, wparam: usize, lparam: isize) {
        let place = |shift: u32| i32::from((lparam >> shift) as i16);
        let mut at = POINT {
            x: place(0),
            y: place(16),
        };
        // SAFETY: the point outlives the call.
        let _ = unsafe { ScreenToClient(self.hwnd, &mut at) };
        let scale = self.scale();
        let at = (at.x as f32 / scale, at.y as f32 / scale);
        let ui = &mut self.parts.borrow_mut().ui;
        ui.mouse_wheel(at, (wparam >> 16) as i16, Instant::now());
    }

    /// Returns false for a key that nothing here wants.
    fn key(&self, key: VIRTUAL_KEY, repeated: bool) -> bool {
        let now = Instant::now();
        let id = {
            let ui = &mut self.parts.borrow_mut().ui;
            let key = match key {
                VK_TAB => {
                    // SAFETY: it only asks.
                    let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                    ui.focus_next(back);
                    return true;
                }
                VK_RETURN | VK_SPACE => None,
                VK_ESCAPE => return ui.escape(now),
                VK_LEFT => Some(Key::Left),
                VK_RIGHT => Some(Key::Right),
                VK_UP => Some(Key::Up),
                VK_DOWN => Some(Key::Down),
                VK_PRIOR => Some(Key::PageUp),
                VK_NEXT => Some(Key::PageDown),
                VK_HOME => Some(Key::Home),
                VK_END => Some(Key::End),
                _ => return false,
            };
            if !ui.uses(key) {
                return false;
            }
            match key {
                Some(key) => ui.key(key),
                // a key that stays down clicks once
                None if repeated => return true,
                None => ui.press_focused(now),
            }
        };
        self.clicked(id);
        true
    }

    /// The windows of the fields get their keys from Windows, so those for the app are taken out before.
    fn key_from_field(&self, message: &MSG) -> Option<u16> {
        // SAFETY: they only ask.
        let (ours, ctrl, alt) = unsafe {
            (
                IsChild(self.hwnd, message.hwnd).as_bool(),
                GetKeyState(i32::from(VK_CONTROL.0)) < 0,
                GetKeyState(i32::from(VK_MENU.0)) < 0,
            )
        };
        let key = VIRTUAL_KEY(message.wParam.0 as u16);
        let function = (VK_F1.0..=VK_F24.0).contains(&key.0);
        let letter = (VK_0.0..=VK_9.0).contains(&key.0) || (VK_A.0..=VK_Z.0).contains(&key.0);
        // copy, paste, undo and so on
        let edits = matches!(key, VK_A | VK_C | VK_V | VK_X | VK_Y | VK_Z);
        // both together are AltGr, which some keyboards need for letters
        let shortcut = ctrl && !alt && letter && !edits;
        (message.message == WM_KEYDOWN && ours && (function || shortcut)).then_some(key.0)
    }

    fn set_dpi(&self, dpi: f32) {
        let changed = self.parts.borrow().surface.set_dpi(dpi);
        if let Err(error) = changed {
            self.failed.set(Some(error));
        }
    }

    fn new_dpi(&self, dpi: f32, suggested: RECT) {
        self.set_dpi(dpi);
        // SAFETY: the window is ours.
        unsafe {
            // The suggested rectangle is for the restored size, so it would shrink a maximized window.
            if !IsZoomed(self.hwnd).as_bool() {
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
        self.redraw(None);
    }

    fn new_theme(&self) {
        let theme = (self.theme.borrow())();
        self.parts.borrow_mut().ui.set_theme(theme, Instant::now());
        self.title_bar();
        self.tell(Event::Show);
    }

    /// Also at the start: Windows draws it light until it hears otherwise.
    fn title_bar(&self) {
        let dark = BOOL::from(self.parts.borrow().ui.theme().is_dark());
        let size = size_of::<BOOL>() as u32;
        let from = (&raw const dark).cast();
        // Windows 10 before 2004 does not know it. Then the title bar stays light.
        // SAFETY: `dark` outlives the call, and has the size that it says.
        let _ =
            unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, from, size) };
    }
}
