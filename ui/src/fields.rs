use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Once;

use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CLEARTYPE_QUALITY, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreateSolidBrush, DT_END_ELLIPSIS, DT_NOPREFIX, DT_SINGLELINE, DT_WORDBREAK, DeleteDC,
    DeleteObject, DrawTextW, EndPaint, FillRect, GetDC, GetTextMetricsW, HBRUSH, HDC, HFONT,
    InvalidateRect, PAINTSTRUCT, ReleaseDC, SRCCOPY, SelectObject, SetBkColor, SetBkMode,
    SetTextColor, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    EM_GETFIRSTVISIBLELINE, EM_GETPASSWORDCHAR, EM_GETSEL, EM_LINESCROLL, EM_REPLACESEL,
    EM_SETLIMITTEXT, EM_SETMARGINS, EM_SETPASSWORDCHAR, EM_SETSEL,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, GetKeyState, SetFocus, VK_CONTROL, VK_ESCAPE, VK_RETURN, VK_SHIFT,
    VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, EC_LEFTMARGIN,
    EC_RIGHTMARGIN, EN_CHANGE, EN_SETFOCUS, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
    GWL_STYLE, GWLP_USERDATA, GWLP_WNDPROC, GetClientRect, GetWindowLongPtrW, GetWindowLongW,
    GetWindowTextLengthW, GetWindowTextW, PRF_CLIENT, PostMessageW, RegisterClassW, SW_SHOWNA,
    SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
    SetWindowTextW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CHAR, WM_COMMAND,
    WM_CTLCOLOREDIT, WM_ENABLE, WM_ERASEBKGND, WM_KEYDOWN, WM_MOUSEWHEEL, WM_NCCREATE,
    WM_NCDESTROY, WM_NULL, WM_PAINT, WM_PRINTCLIENT, WM_SETFONT, WNDCLASSW, WNDPROC, WS_CHILD,
    WS_CLIPCHILDREN, WS_EX_NOPARENTNOTIFY, WS_VISIBLE,
};
use windows::core::{HSTRING, w};

use crate::field::Kind;
use crate::scroll::wheel_lines;
use crate::{Area, Color, Theme, Ui};

/// The texts of the [`Field`](crate::Field)s in a window.
///
/// Each one is a real edit control of Windows inside the frame that [`Ui`] draws. So every keyboard, input
/// method, clipboard tool and screen reader works with it.
///
/// Keep it next to the [`Ui`], and call [`update`](Self::update) after your messages. It needs a window that is
/// drawn in `WM_PAINT`: a [`LayeredSurface`](parton::LayeredSurface) covers what is in its window.
pub struct Fields<Id> {
    window: HWND,
    inputs: Vec<(Id, Rc<Input>)>,
    heard: Rc<Heard>,
    /// What the inputs look like, and what it was made from.
    style: Option<(Rc<Style>, Source)>,
    events: VecDeque<(Id, FieldEvent)>,
    /// The field that had the focus the last time. The window may have been left since.
    focus: Option<Id>,
}

/// What the user did in a [`Field`](crate::Field).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    /// The text is another one now.
    Changed,
    /// The Enter key.
    Entered,
}

/// Calls Windows, and Windows may call your window procedure before it returns. So first let go of
/// everything that the window procedure needs.
#[must_use = "the fields are at their old place until then"]
pub struct FieldChanges(Vec<Change>);

enum Change {
    /// With the style when anything else is new too.
    Place(Rc<Input>, Place, Option<Rc<Style>>),
    /// None for the window itself.
    Focus(Option<Rc<Input>>, HWND),
    Select(Rc<Input>),
    Clear(Rc<Input>),
    Remove(Rc<Input>),
}

type Source = (String, f32, u32, [Color; 3]);

/// One edit control, in a window of our own that hears what it tells its parent.
struct Input {
    parent: HWND,
    host: Cell<HWND>,
    edit: Cell<HWND>,
    /// Nobody sees it. Windows takes the name of an edit control from the text before it.
    label: Cell<HWND>,
    kind: RefCell<Kind>,
    /// It has more than one line. That can't change later.
    several: Cell<bool>,
    /// What the wheel turned since the last whole line, in 120ths of one.
    turned: Cell<i32>,
    /// The window procedure that it had before.
    procedure: Cell<WNDPROC>,
    /// The text until the edit control is there.
    text: RefCell<String>,
    /// The app changes the text, not the user.
    quiet: Cell<bool>,
    placed: Cell<Place>,
    style: RefCell<Option<Rc<Style>>>,
    heard: Rc<Heard>,
}

/// Where an edit control is, in pixels.
#[derive(Clone, Copy, Default, PartialEq)]
struct Place {
    all: RECT,
    /// The rest is scrolled away.
    seen: RECT,
}

/// What happened in the inputs since the last [`Fields::update`].
#[derive(Default)]
struct Heard(RefCell<Vec<(HWND, Said)>>);

#[derive(Clone, Copy)]
enum Said {
    Focus,
    Changed,
    Entered,
    Tab { back: bool },
}

/// The font and the colours. They have to be there for as long as an input uses them.
struct Style {
    font: HFONT,
    /// The height of a line, in pixels.
    line: i32,
    /// For the text, and for the text of one that is off.
    ink: [COLORREF; 2],
    hint: [COLORREF; 2],
    paper: COLORREF,
    brush: HBRUSH,
}

impl<Id: Clone + PartialEq> Fields<Id> {
    /// `hwnd` is your window. From now on what you draw leaves out the windows in it.
    pub fn new(hwnd: *mut c_void) -> Self {
        let window = HWND(hwnd);
        // SAFETY: it only changes a number of the window. For no window it fails.
        unsafe {
            let style = GetWindowLongW(window, GWL_STYLE);
            SetWindowLongW(window, GWL_STYLE, style | WS_CLIPCHILDREN.0 as i32);
        }
        Self {
            window,
            inputs: Vec::new(),
            heard: Rc::default(),
            style: None,
            events: VecDeque::new(),
            focus: None,
        }
    }

    /// Takes over what the user did, and makes the fields fit to what `ui` shows now. Call it after your
    /// messages, before you ask [`Ui::needs_frame`].
    pub fn update(&mut self, ui: &mut Ui<Id>) -> Option<FieldChanges> {
        self.listen(ui);
        let mut changes = Vec::new();
        let wanted: Vec<_> = ui
            .fields()
            .map(|(field, area, window)| (field.clone(), area, window))
            .collect();
        let (gone, stay) = std::mem::take(&mut self.inputs)
            .into_iter()
            .partition(|(id, _)| !wanted.iter().any(|(field, ..)| field.id == *id));
        self.inputs = stay;
        // SAFETY: a window that is gone gives 0.
        let dpi = unsafe { GetDpiForWindow(self.window) }.max(1);
        let style = self.style(ui.theme(), dpi);
        for (field, area, window) in &wanted {
            let input = self.input(&field.id);
            let place = place(
                *area,
                *window,
                field.kind.sides(),
                dpi as f32 / 96.0,
                style.line * i32::from(field.kind.lines),
            );
            let old = input.style.borrow().clone();
            let same = old.is_some_and(|old| Rc::ptr_eq(&old, &style));
            let same = same && *input.kind.borrow() == field.kind;
            if !same || input.placed.get() != place {
                input.kind.replace(field.kind.clone());
                changes.push(Change::Place(input, place, (!same).then(|| style.clone())));
            }
        }
        for (field, ..) in wanted.iter().filter(|(field, ..)| field.kind.search) {
            let filled = self.input(&field.id).is_filled();
            ui.set_filled(&field.id, filled);
        }
        let clear = ui.take_clear().map(|id| Change::Clear(self.input(&id)));
        let id = focused(ui).cloned();
        let focus = id.as_ref().map(|id| self.input(id));
        let came = std::mem::replace(&mut self.focus, id.clone()) != id;
        // SAFETY: it only asks.
        let now = unsafe { GetFocus() };
        let ours = !now.is_invalid()
            && (now == self.window
                || self
                    .inputs
                    .iter()
                    .chain(&gone)
                    .any(|(_, i)| i.edit.get() == now));
        let to = focus.as_ref().map_or(self.window, |input| input.edit.get());
        if ours && now != to {
            changes.push(Change::Focus(focus.clone(), self.window));
        }
        // As everywhere in Windows, so that the user can write over it. Who clicks wants a place in it.
        if let Some(input) = focus.as_ref().filter(|_| came && ui.focus_from_keys())
            && input.kind.borrow().lines == 1
        {
            changes.push(Change::Select(input.clone()));
        }
        changes.extend(clear);
        ui.set_typing(ours && focus.is_some());
        // After the focus went away from them, or Windows picks another place for it.
        changes.extend(gone.into_iter().map(|(_, input)| Change::Remove(input)));
        (!changes.is_empty()).then_some(FieldChanges(changes))
    }

    /// What the user did, one after the other. Ask until it is None.
    pub fn event(&mut self) -> Option<(Id, FieldEvent)> {
        self.events.pop_front()
    }

    /// Whether the user did something in a field that the app does not know of yet.
    pub(crate) fn heard_something(&self) -> bool {
        !self.events.is_empty() || !self.heard.0.borrow().is_empty()
    }

    /// Whether it needs an [`update`](Self::update) before the next key. That key may be for another field, or not
    /// belong to the text that the user is done with.
    pub(crate) fn is_due(&self, ui: &Ui<Id>) -> bool {
        let heard = self.heard.0.borrow();
        let mut heard = heard.iter();
        heard.any(|(_, said)| matches!(said, Said::Entered | Said::Tab { .. }))
            || self.events.iter().any(|(_, e)| *e == FieldEvent::Entered)
            || self.focus.as_ref() != focused(ui)
    }

    /// Empty when there is no such field.
    pub fn text(&self, id: &Id) -> String {
        let input = self.inputs.iter().find(|(input, _)| input == id);
        input.map_or(String::new(), |(_, input)| input.text())
    }

    /// Also for a field that [`Ui::show`] gets next. It is no [`FieldEvent::Changed`].
    pub fn set_text(&mut self, id: &Id, text: &str) {
        self.input(id).set_text(text);
    }

    fn input(&mut self, id: &Id) -> Rc<Input> {
        if let Some((_, input)) = self.inputs.iter().find(|(input, _)| input == id) {
            return input.clone();
        }
        let input = Rc::new(Input {
            parent: self.window,
            host: Cell::default(),
            edit: Cell::default(),
            label: Cell::default(),
            kind: RefCell::default(),
            several: Cell::new(false),
            turned: Cell::new(0),
            procedure: Cell::new(None),
            text: RefCell::default(),
            quiet: Cell::new(false),
            placed: Cell::default(),
            style: RefCell::new(None),
            heard: self.heard.clone(),
        });
        self.inputs.push((id.clone(), input.clone()));
        input
    }

    fn listen(&mut self, ui: &mut Ui<Id>) {
        for (edit, said) in self.heard.0.take() {
            let input = self
                .inputs
                .iter()
                .find(|(_, input)| input.edit.get() == edit);
            // It may have been removed since.
            let Some((id, _)) = input else {
                continue;
            };
            match said {
                Said::Focus => ui.focus_field(id),
                Said::Tab { back } => {
                    ui.focus_field(id);
                    ui.focus_next(back);
                }
                Said::Entered => self.events.push_back((id.clone(), FieldEvent::Entered)),
                Said::Changed => {
                    ui.show_focus();
                    let event = (id.clone(), FieldEvent::Changed);
                    if self.events.back() != Some(&event) {
                        self.events.push_back(event);
                    }
                }
            }
        }
    }

    fn style(&mut self, theme: &Theme, dpi: u32) -> Rc<Style> {
        let colors = [theme.on_window, theme.hint, theme.field];
        let source = (theme.font.clone(), theme.font_size, dpi, colors);
        if let Some((style, from)) = &self.style
            && *from == source
        {
            return style.clone();
        }
        let style = Rc::new(Style::new(theme, dpi));
        self.style = Some((style.clone(), source));
        style
    }
}

/// The field that should have the focus.
fn focused<Id: Clone + PartialEq>(ui: &Ui<Id>) -> Option<&Id> {
    let focus = ui.focus()?;
    let mut fields = ui.fields();
    fields
        .any(|(field, ..)| field.id == *focus && !field.kind.disabled)
        .then_some(focus)
}

impl<Id> Drop for Fields<Id> {
    fn drop(&mut self) {
        for (_, input) in &self.inputs {
            input.remove();
        }
    }
}

impl FieldChanges {
    pub fn apply(self) {
        for change in self.0 {
            match change {
                Change::Place(input, place, style) => {
                    if let Some(style) = style {
                        input.dress(style);
                    }
                    input.place(place);
                }
                Change::Remove(input) => input.remove(),
                Change::Clear(input) => input.clear(),
                Change::Select(input) => {
                    let all = (Some(WPARAM(0)), Some(LPARAM(-1)));
                    // SAFETY: for a window that is gone it does nothing.
                    unsafe { SendMessageW(input.edit.get(), EM_SETSEL, all.0, all.1) };
                }
                Change::Focus(input, window) => {
                    let to = input.map_or(window, |input| input.edit.get());
                    // SAFETY: for a window that is gone it fails.
                    let _ = unsafe { SetFocus(Some(to)) };
                }
            }
        }
    }
}

impl Input {
    /// Makes it look and behave as the app wants.
    fn dress(self: &Rc<Self>, style: Rc<Style>) {
        let several = self.kind.borrow().lines > 1;
        let mut focused = false;
        if !self.host.get().is_invalid() && self.several.get() != several {
            // SAFETY: it only asks.
            focused = unsafe { GetFocus() } == self.edit.get();
            let text = self.text();
            self.remove();
            self.text.replace(text);
        }
        if self.host.get().is_invalid() {
            // a new one has no font yet
            self.style.replace(None);
            self.create();
        }
        let edit = self.edit.get();
        let font = WPARAM(style.font.0 as usize);
        // The old one goes away only when it is not used any more.
        let old = self.style.replace(Some(style));
        // SAFETY: the windows are ours, and the font stays there with the style.
        unsafe {
            if old.is_none_or(|old| old.font.0 as usize != font.0) {
                SendMessageW(edit, WM_SETFONT, Some(font), None);
                // The frame has some already. A new font brings them back.
                let both = WPARAM((EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize);
                SendMessageW(edit, EM_SETMARGINS, Some(both), Some(LPARAM(0)));
            }
            let Kind {
                name,
                password,
                disabled,
                ..
            } = self.kind.borrow().clone();
            let _ = SetWindowTextW(self.label.get(), &HSTRING::from(name));
            let _ = EnableWindow(edit, !disabled);
            let letter = WPARAM(if password { DOT } else { 0 });
            if SendMessageW(edit, EM_GETPASSWORDCHAR, None, None).0 as usize != letter.0 {
                SendMessageW(edit, EM_SETPASSWORDCHAR, Some(letter), None);
            }
            let _ = InvalidateRect(Some(edit), None, false);
            if focused {
                let _ = SetFocus(Some(edit));
            }
        }
    }

    fn place(&self, place: Place) {
        let (host, Place { all, seen }) = (self.host.get(), place);
        let size = |area: RECT| (area.right - area.left, area.bottom - area.top);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: the windows are ours.
        unsafe {
            let (width, height) = size(all);
            let (left, top) = (all.left - seen.left, all.top - seen.top);
            let _ = SetWindowPos(self.edit.get(), None, left, top, width, height, flags);
            let (width, height) = size(seen);
            let _ = SetWindowPos(host, None, seen.left, seen.top, width, height, flags);
            let _ = ShowWindow(host, SW_SHOWNA);
        }
        self.placed.set(place);
    }

    /// Without a place, nobody sees it yet.
    fn create(self: &Rc<Self>) {
        register();
        let own = Rc::into_raw(self.clone());
        // SAFETY: the window owns `own` from now on, and gives it back in WM_NCDESTROY. The edit control inside
        // goes away before that. The names outlive the calls.
        unsafe {
            let host = CreateWindowExW(
                WS_EX_NOPARENTNOTIFY,
                HOST,
                None,
                WS_CHILD | WS_CLIPCHILDREN,
                0,
                0,
                0,
                0,
                Some(self.parent),
                None,
                Some(instance()),
                Some(own.cast()),
            );
            let Ok(host) = host else {
                // The window of the app is gone, so nobody writes here any more.
                return;
            };
            let label = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                None,
                WS_CHILD,
                0,
                0,
                0,
                0,
                Some(host),
                None,
                Some(instance()),
                None,
            );
            // without it only the name is missing
            self.label.set(label.unwrap_or_default());
            let several = self.kind.borrow().lines > 1;
            self.several.set(several);
            let lines = if several {
                ES_MULTILINE | ES_AUTOVSCROLL
            } else {
                ES_AUTOHSCROLL
            };
            let edit = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("EDIT"),
                None,
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(lines as u32),
                0,
                0,
                0,
                0,
                Some(host),
                None,
                Some(instance()),
                None,
            );
            let Ok(edit) = edit else {
                let _ = DestroyWindow(host);
                return;
            };
            SetWindowLongPtrW(edit, GWLP_USERDATA, own as _);
            let ours = edit_procedure as *const ();
            let before = SetWindowLongPtrW(edit, GWLP_WNDPROC, ours as _) as *const ();
            self.procedure
                .set(std::mem::transmute::<*const (), WNDPROC>(before));
            self.edit.set(edit);
            // Without this nobody can write more than 30,000 letters.
            SendMessageW(edit, EM_SETLIMITTEXT, Some(WPARAM(0)), None);
        }
        // Windows makes no window with a text of 64 KB.
        let text = self.text.take();
        self.set_text(&text);
    }

    fn remove(&self) {
        let host = self.host.get();
        if !host.is_invalid() {
            // SAFETY: it is our window, and it was still there.
            let _ = unsafe { DestroyWindow(host) };
        }
    }

    fn text(&self) -> String {
        let edit = self.edit.get();
        if edit.is_invalid() {
            return self.text.borrow().clone();
        }
        // SAFETY: the buffer is as long as it says.
        unsafe {
            let mut text = vec![0; GetWindowTextLengthW(edit) as usize + 1];
            let length = GetWindowTextW(edit, &mut text);
            String::from_utf16_lossy(&text[..length as usize]).replace("\r\n", "\n")
        }
    }

    fn set_text(&self, text: &str) {
        let edit = self.edit.get();
        if edit.is_invalid() {
            self.text.replace(text.into());
            return;
        }
        self.quiet.set(true);
        // SAFETY: the text outlives the call.
        let _ = unsafe { SetWindowTextW(edit, &to_windows(text)) };
        self.quiet.set(false);
    }

    /// The edit control clears its background and then writes the text. Windows can show the moment between the
    /// two, so both go into a picture first.
    fn paint(&self) {
        let edit = self.edit.get();
        let mut client = RECT::default();
        let mut paint = PAINTSTRUCT::default();
        // SAFETY: the edit control is ours, and all that is made here goes away at the end.
        unsafe {
            let _ = GetClientRect(edit, &mut client);
            let dc = BeginPaint(edit, &mut paint);
            let picture = CreateCompatibleDC(Some(dc));
            let (width, height) = (client.right.max(1), client.bottom.max(1));
            let bitmap = CreateCompatibleBitmap(dc, width, height);
            let before = SelectObject(picture, bitmap.into());
            if let Some(style) = &*self.style.borrow() {
                FillRect(picture, &client, style.brush);
            }
            let (to, parts) = (WPARAM(picture.0 as usize), LPARAM(PRF_CLIENT as isize));
            CallWindowProcW(self.procedure.get(), edit, WM_PRINTCLIENT, to, parts);
            // for no letters at all DrawTextW reads what it should not
            let mut hint: Vec<_> = self.kind.borrow().hint.encode_utf16().collect();
            if let Some(style) = &*self.style.borrow()
                && !hint.is_empty()
                && GetWindowTextLengthW(edit) == 0
            {
                let font = SelectObject(picture, style.font.into());
                SetTextColor(
                    picture,
                    style.hint[usize::from(self.kind.borrow().disabled)],
                );
                SetBkMode(picture, TRANSPARENT);
                let lines = if self.several.get() {
                    DT_WORDBREAK
                } else {
                    DT_SINGLELINE
                };
                let how = DT_NOPREFIX | DT_END_ELLIPSIS | lines;
                DrawTextW(picture, &mut hint, &mut client, how);
                SelectObject(picture, font);
            }
            let _ = BitBlt(dc, 0, 0, width, height, Some(picture), 0, 0, SRCCOPY);
            SelectObject(picture, before);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(picture);
            let _ = EndPaint(edit, &paint);
        }
    }

    fn is_filled(&self) -> bool {
        let edit = self.edit.get();
        // SAFETY: it only asks.
        !self.text.borrow().is_empty()
            || !edit.is_invalid() && unsafe { GetWindowTextLengthW(edit) } > 0
    }

    /// As if the user did it, so it can be undone.
    fn clear(&self) {
        let edit = self.edit.get();
        let nothing = LPARAM(w!("").0 as isize);
        // SAFETY: the empty text outlives the call. For a window that is gone it does nothing.
        unsafe {
            SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            SendMessageW(edit, EM_REPLACESEL, Some(WPARAM(1)), Some(nothing));
        }
    }

    /// What is selected, or the word before the cursor.
    fn delete_word(&self) {
        let edit = self.edit.get();
        let (mut start, mut end) = (0_u32, 0_u32);
        let from = Some(WPARAM(&raw mut start as usize));
        let to = Some(LPARAM(&raw mut end as isize));
        // SAFETY: Windows writes one number to each of the two. The buffer is as long as it says, and the empty text
        // outlives the call.
        unsafe {
            SendMessageW(edit, EM_GETSEL, from, to);
            if start == end {
                let mut text = vec![0; GetWindowTextLengthW(edit) as usize + 1];
                let length = GetWindowTextW(edit, &mut text) as usize;
                let before = &text[..length.min(end as usize)];
                // dots don't tell where a word starts
                let hidden = self.kind.borrow().password;
                let start = if hidden { 0 } else { word_start(before) };
                SendMessageW(
                    edit,
                    EM_SETSEL,
                    Some(WPARAM(start)),
                    Some(LPARAM(end as isize)),
                );
            }
            let nothing = LPARAM(w!("").0 as isize);
            // it can be undone
            SendMessageW(edit, EM_REPLACESEL, Some(WPARAM(1)), Some(nothing));
        }
    }

    /// Returns false when it is at the end already.
    fn wheel(&self, turned: i16) -> bool {
        const NOTCH: i32 = 120;
        // no more than can be seen at once
        let seen = self.kind.borrow().lines.into();
        let lines = wheel_lines().map_or(seen, |lines| lines.min(seen)) as i32;
        // A touchpad turns it in small steps.
        let turned = self.turned.get() + i32::from(turned) * lines;
        self.turned.set(turned % NOTCH);
        let down = LPARAM((-turned / NOTCH) as isize);
        let edit = self.edit.get();
        // SAFETY: only numbers go into the messages.
        unsafe {
            let first = || SendMessageW(edit, EM_GETFIRSTVISIBLELINE, None, None);
            let before = first();
            SendMessageW(edit, EM_LINESCROLL, None, Some(down));
            down.0 == 0 || first() != before
        }
    }

    fn say(&self, said: Said) {
        self.heard.0.borrow_mut().push((self.edit.get(), said));
        // The app may only look after a message of its own.
        // SAFETY: only numbers go into the message. For a window that is gone it fails.
        let _ = unsafe { PostMessageW(Some(self.parent), WM_NULL, WPARAM(0), LPARAM(0)) };
    }
}

impl Style {
    fn new(theme: &Theme, dpi: u32) -> Self {
        let height = -(theme.font_size * dpi as f32 / 96.0).round() as i32;
        let face = HSTRING::from(theme.font.as_str());
        let color = |color: Color| {
            let part = |part: f32, shift| ((part.clamp(0.0, 1.0) * 255.0).round() as u32) << shift;
            COLORREF(part(color.red, 0) | part(color.green, 8) | part(color.blue, 16))
        };
        let paper = color(theme.field);
        let both = |ink| [color(ink), color(theme.off_ink(ink))];
        // SAFETY: the name outlives the call, and the DC is given back with the font it had.
        unsafe {
            let font = CreateFontW(
                height,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                Default::default(),
                Default::default(),
                Default::default(),
                CLEARTYPE_QUALITY,
                0,
                &face,
            );
            let dc = GetDC(None);
            let old = SelectObject(dc, font.into());
            let mut metrics = TEXTMETRICW::default();
            let _ = GetTextMetricsW(dc, &mut metrics);
            SelectObject(dc, old);
            ReleaseDC(None, dc);
            Self {
                font,
                line: metrics.tmHeight.max(1),
                ink: both(theme.on_window),
                hint: both(theme.hint),
                paper,
                brush: CreateSolidBrush(paper),
            }
        }
    }
}

impl Drop for Style {
    fn drop(&mut self) {
        // SAFETY: no input uses them any more.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.brush.into());
        }
    }
}

/// Where the text is in the frame of a field. `height` is for all lines that are seen at once. The field is only seen
/// in `window`.
fn place(
    area: Area,
    window: Option<Area>,
    (left, right): (f32, f32),
    scale: f32,
    height: i32,
) -> Place {
    let pixels = |area: Area| {
        let edge = |units: f32| (units * scale).round() as i32;
        RECT {
            left: edge(area.left),
            top: edge(area.top),
            right: edge(area.right),
            bottom: edge(area.bottom),
        }
    };
    let mut all = pixels(Area {
        left: area.left + left,
        right: (area.right - right).max(area.left + left),
        ..area
    });
    let height = height.min(all.bottom - all.top);
    all.top += (all.bottom - all.top - height) / 2;
    all.bottom = all.top + height;
    let mut seen = all;
    if let Some(window) = window.map(pixels) {
        seen.left = all.left.max(window.left);
        seen.top = all.top.max(window.top);
        seen.right = all.right.min(window.right).max(seen.left);
        seen.bottom = all.bottom.min(window.bottom).max(seen.top);
    }
    Place { all, seen }
}

/// Where the last word starts: before it are spaces, a new line or other signs.
fn word_start(text: &[u16]) -> usize {
    const RETURN: u16 = 13;
    const NEW_LINE: u16 = 10;
    // a space, a tab, and the wide spaces
    let is_space = |letter: u16| matches!(letter, 32 | 9 | 0xA0 | 0x3000);
    let is_end = |letter: u16| matches!(letter, RETURN | NEW_LINE);
    // All that is not ASCII counts as a letter, so accents on their own stay with theirs.
    let is_sign = |letter: u16| {
        let ascii = u8::try_from(letter).unwrap_or(b'a');
        ascii.is_ascii_punctuation() && ascii != b'_'
    };
    let back = |from: usize, goes: &dyn Fn(u16) -> bool| {
        let stop = text[..from].iter().rposition(|letter| !goes(*letter));
        stop.map_or(0, |at| at + 1)
    };
    let end = back(text.len(), &is_space);
    match text[..end].last() {
        None => 0,
        Some(last) if is_end(*last) => {
            // only the new line, or the spaces after it
            if end < text.len() {
                end
            } else {
                end - if text.ends_with(&[RETURN, NEW_LINE]) {
                    2
                } else {
                    1
                }
            }
        }
        Some(last) if is_sign(*last) => back(end, &is_sign),
        _ => back(end, &|letter| {
            !is_space(letter) && !is_end(letter) && !is_sign(letter)
        }),
    }
}

/// An edit control ends a line with two letters.
fn to_windows(text: &str) -> HSTRING {
    HSTRING::from(text.replace("\r\n", "\n").replace('\n', "\r\n"))
}

/// For each letter of a password.
const DOT: usize = '●' as usize;

const HOST: windows::core::PCWSTR = w!("PartonField");

pub(crate) fn instance() -> HINSTANCE {
    // SAFETY: it only asks for the program itself.
    let module = unsafe { GetModuleHandleW(None) };
    module.map_or(HINSTANCE::default(), Into::into)
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(host_procedure),
            hInstance: instance(),
            lpszClassName: HOST,
            ..Default::default()
        };
        // SAFETY: the name is there for as long as the program.
        unsafe { RegisterClassW(&class) };
    });
}

unsafe extern "system" fn host_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the pointer comes from `Input::create`. The window owns it from WM_NCCREATE to WM_NCDESTROY.
    unsafe {
        if msg == WM_NCCREATE {
            let own = (*(lparam.0 as *const CREATESTRUCTW)).lpCreateParams;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, own as _);
            (*own.cast::<Input>()).host.set(hwnd);
        }
        let own = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Input;
        let Some(input) = own.as_ref() else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };
        match msg {
            WM_COMMAND if lparam.0 == input.edit.get().0 as isize => {
                match (wparam.0 >> 16) as u32 {
                    EN_CHANGE => {
                        // The edit control only paints its letters, and there may be a hint under them.
                        if !input.kind.borrow().hint.is_empty() {
                            let _ = InvalidateRect(Some(input.edit.get()), None, false);
                        }
                        if !input.quiet.get() {
                            input.say(Said::Changed);
                        }
                    }
                    EN_SETFOCUS => input.say(Said::Focus),
                    _ => {}
                }
            }
            WM_CTLCOLOREDIT => {
                if let Some(style) = &*input.style.borrow() {
                    let dc = HDC(wparam.0 as _);
                    SetTextColor(dc, style.ink[usize::from(input.kind.borrow().disabled)]);
                    SetBkColor(dc, style.paper);
                    return LRESULT(style.brush.0 as isize);
                }
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                input.host.set(HWND::default());
                input.edit.set(HWND::default());
                input.label.set(HWND::default());
                drop(Rc::from_raw(own));
            }
            _ => {}
        }
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe extern "system" fn edit_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    const TAB: u16 = VK_TAB.0;
    const RETURN: u16 = VK_RETURN.0;
    const ESCAPE: u16 = VK_ESCAPE.0;
    const CTRL_RETURN: u16 = 10;
    const CTRL_A: u16 = 1;
    const CTRL_BACKSPACE: u16 = 127;
    // SAFETY: it is a child of the window that owns the input, so it goes away first.
    unsafe {
        let input = &*(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Input);
        match (msg, wparam.0 as u16) {
            (WM_KEYDOWN, TAB) => {
                let back = GetKeyState(VK_SHIFT.0.into()) < 0;
                input.say(Said::Tab { back });
                return LRESULT(0);
            }
            (WM_KEYDOWN, RETURN)
                if !input.several.get() || GetKeyState(VK_CONTROL.0.into()) < 0 =>
            {
                // a key that stays down enters once
                if lparam.0 & 1 << 30 == 0 {
                    input.say(Said::Entered);
                }
                return LRESULT(0);
            }
            (WM_KEYDOWN, ESCAPE) if input.kind.borrow().search && input.is_filled() => {
                input.clear();
                return LRESULT(0);
            }
            // It was for the text. The window may close with it, so the user has to press it again.
            (WM_KEYDOWN, ESCAPE) if input.kind.borrow().search && lparam.0 & 1 << 30 != 0 => {
                return LRESULT(0);
            }
            // It means nothing in a field, but maybe something in the window.
            (WM_KEYDOWN, ESCAPE) => {
                let _ = PostMessageW(Some(input.parent), msg, wparam, lparam);
                return LRESULT(0);
            }
            // Windows already keeps the user out. If the edit control knew, it would not use our colours.
            (WM_ENABLE, _) => return LRESULT(0),
            (WM_ERASEBKGND, _) => return LRESULT(1),
            (WM_PAINT, _) => {
                input.paint();
                return LRESULT(0);
            }
            // The edit control writes these into the text.
            (WM_CHAR, CTRL_A) => {
                SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                return LRESULT(0);
            }
            (WM_CHAR, CTRL_BACKSPACE) => {
                input.delete_word();
                return LRESULT(0);
            }
            // Without a scroll bar of its own it does not listen to the wheel, and keeps it from the window.
            (WM_MOUSEWHEEL, _) => {
                if input.several.get() && input.wheel((wparam.0 >> 16) as i16) {
                    return LRESULT(0);
                }
                // This one passes it on to the window around it.
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            // It would only beep.
            (WM_CHAR, TAB | CTRL_RETURN | ESCAPE) => return LRESULT(0),
            (WM_CHAR, RETURN) if !input.several.get() => return LRESULT(0),
            _ => {}
        }
        CallWindowProcW(input.procedure.get(), hwnd, msg, wparam, lparam)
    }
}
