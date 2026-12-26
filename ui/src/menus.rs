use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Once;
use std::time::{Duration, Instant};

use parton::{LayeredSurface, Motion};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect,
    ScreenToClient,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::SetCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, RegisterClassW, SW_SHOWNA,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_CAPTURECHANGED, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCCREATE, WM_NCDESTROY, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::{Result, w};
use windows_text::{TextFormat, TextLayout};

use crate::fields::instance;
use crate::shadow::reach;
use crate::{Area, Group, Label, Menu, Theme, Ui};

/// Between the button and its list.
const GAP: f32 = 6.0;
/// Between the rows and the edge.
const PADDING: f32 = 5.0;
/// On both sides of what is in a row.
const SIDE: f32 = 12.0;
/// Between a text and the tick, and how wide that is.
const TICK: f32 = 30.0;
/// The list and what is around it do not come closer to the edge of the screen.
const EDGE: f32 = 4.0;
/// Only the rows have an `id`, and nobody asks for it.
const LIST: usize = usize::MAX;
/// How long it takes to come out of the button, and how far it moves.
const COMES: Duration = Duration::from_millis(140);
const WAY: f32 = 8.0;

/// The list of the [`Menu`] that is open.
///
/// It is a window of its own, so it can be larger than yours, and lies above the text fields. It is only there while a
/// menu is open, and never takes the keyboard.
///
/// Keep it next to the [`Ui`], and call [`update`](Self::update) after your messages.
pub struct Menus<Id> {
    window: HWND,
    open: Option<(Id, Rc<Popup>)>,
}

/// Calls Windows, and Windows may call your window procedure before it returns. So first let go of everything that the
/// window procedure needs.
#[must_use = "nobody sees the menu until then"]
pub struct MenuChanges(Vec<Change>);

enum Change {
    Draw(Rc<Popup>),
    Close(Rc<Popup>),
}

struct Popup {
    owner: HWND,
    window: Cell<HWND>,
    surface: RefCell<Option<LayeredSurface>>,
    ui: RefCell<Ui<usize>>,
    menu: MenuRows,
    /// The row that is lit up.
    row: Cell<Option<usize>>,
    /// The one that the mouse went to. The list does not scroll for it, or it would run away from the mouse.
    pointed: Cell<Option<usize>>,
    place: Place,
    /// From 0 to 1 while it comes out of the button.
    came: Motion,
    /// How far it was when `show` looked the last time.
    at: Cell<f32>,
    heard: RefCell<Vec<Said>>,
}

/// What it shows. When any of it changes, it is another menu.
#[derive(PartialEq)]
struct MenuRows {
    choices: Vec<String>,
    chosen: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// On the screen, in pixels.
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    /// Around the card, for its shadow. In units of 1/96 inch.
    around: f32,
    scale: f32,
    /// Not all rows can be seen.
    scrolls: bool,
    /// It is above the button.
    up: bool,
}

/// In units of 1/96 inch from the top left corner of the window.
enum Said {
    Moved((f32, f32)),
    Down((f32, f32)),
    Up((f32, f32)),
    Wheel((f32, f32), i16),
    /// Something else took the mouse.
    Lost,
}

impl<Id: Clone + PartialEq> Menus<Id> {
    /// `hwnd` is your window.
    pub fn new(hwnd: *mut c_void) -> Self {
        Self {
            window: HWND(hwnd),
            open: None,
        }
    }

    /// Takes over what the user did, and opens or closes the list. Call it after your messages, before you ask
    /// [`Ui::new_row`] and [`Ui::needs_frame`].
    pub fn update(&mut self, ui: &mut Ui<Id>, now: Instant) -> Option<MenuChanges> {
        if let Some((_, popup)) = &self.open {
            popup.listen(ui, now);
        }
        let wanted = ui.menu().map(|(menu, button, row)| {
            let rows = MenuRows {
                choices: menu.choices.clone(),
                chosen: menu.chosen,
            };
            let place = place(self.window, menu, button, ui.theme());
            (menu.id.clone(), rows, place, row)
        });
        let wanted = wanted.map(|(id, rows, (place, card), row)| {
            ui.menu_at(card);
            (id, rows, place, row)
        });
        let mut changes = Vec::new();
        let stays = matches!((&self.open, &wanted), (Some((id, popup)), Some((wanted, rows, place, _)))
            if id == wanted && popup.menu == *rows && popup.place == *place);
        if !stays && let Some((id, popup)) = self.open.take() {
            changes.push(Change::Close(popup));
            // the window or the button moved away from it
            if wanted.as_ref().is_some_and(|(wanted, ..)| *wanted == id) {
                ui.close_menu(now);
                return Some(MenuChanges(changes));
            }
        }
        if let Some((id, menu, place, row)) = wanted {
            let popup = match &self.open {
                Some((_, popup)) => popup.clone(),
                None => {
                    let popup = Popup::new(self.window, menu, place, ui.theme(), now);
                    self.open = Some((id, popup.clone()));
                    popup
                }
            };
            if popup.show(row, now) {
                changes.push(Change::Draw(popup));
            }
        }
        (!changes.is_empty()).then_some(MenuChanges(changes))
    }

    /// The same as [`Ui::needs_frame`] for the list: it is scrolling. Then wait for a
    /// [`FrameTimer`](parton::FrameTimer), and [`update`](Self::update) draws.
    pub fn needs_frame(&self) -> bool {
        let popup = self.open.as_ref().map(|(_, popup)| popup);
        popup.is_some_and(|popup| popup.at.get() < 1.0 || popup.ui.borrow().needs_frame())
    }
}

impl<Id> Drop for Menus<Id> {
    fn drop(&mut self) {
        if let Some((_, popup)) = &self.open {
            popup.close();
        }
    }
}

impl MenuChanges {
    /// When Windows has no room for a picture, the list can't be seen, and the next try is with the next change.
    pub fn apply(self) -> Result<()> {
        self.0.into_iter().try_for_each(|change| match change {
            Change::Draw(popup) => popup.draw(),
            Change::Close(popup) => {
                popup.close();
                Ok(())
            }
        })
    }
}

impl Popup {
    fn new(owner: HWND, menu: MenuRows, place: Place, theme: &Theme, now: Instant) -> Rc<Self> {
        let mut ui = Ui::new(of_menu(theme));
        ui.set_size(
            (
                place.width as f32 / place.scale,
                place.height as f32 / place.scale,
            ),
            now,
        );
        let mut came = Motion::new(0.0);
        came.ease_to(1.0, COMES, now);
        Rc::new(Self {
            owner,
            window: Cell::default(),
            surface: RefCell::new(None),
            ui: RefCell::new(ui),
            menu,
            row: Cell::new(None),
            pointed: Cell::new(None),
            place,
            came,
            at: Cell::new(-1.0),
            heard: RefCell::default(),
        })
    }

    fn listen<Id: Clone + PartialEq>(&self, menu: &mut Ui<Id>, now: Instant) {
        let mut ui = self.ui.borrow_mut();
        for said in self.heard.take() {
            match said {
                Said::Moved(at) => {
                    ui.mouse_moved(Some(at), now);
                    if let Some(row) = ui.row_at_mouse() {
                        self.pointed.set(Some(row));
                        menu.point_to(Some(row));
                    }
                }
                Said::Down(at) if self.card(&ui).contains(at) => {
                    ui.mouse_down(at, now);
                }
                Said::Down(_) | Said::Lost => {
                    menu.close_menu(now);
                }
                Said::Up(at) => {
                    let scrolled = ui.has_bar();
                    ui.mouse_up(at, now);
                    if let Some(row) = ui.row_at_mouse().filter(|_| !scrolled) {
                        menu.choose(row, now);
                    }
                }
                Said::Wheel(at, turned) => {
                    ui.mouse_wheel(at, turned, now);
                }
            }
        }
        // the menu knows the row already
        ui.new_row();
    }

    fn card(&self, ui: &Ui<usize>) -> Area {
        let (width, height) = ui.size();
        let around = self.place.around;
        Area {
            left: around,
            top: around,
            right: width - around,
            bottom: height - around,
        }
    }

    /// Lights up `row`. Returns whether there is something to draw.
    fn show(&self, row: Option<usize>, now: Instant) -> bool {
        let mut ui = self.ui.borrow_mut();
        let first = self.window.get().is_invalid();
        if first || self.row.replace(row) != row {
            self.row.set(row);
            self.fill(&mut ui, now);
            if self.pointed.take() != row || first {
                ui.reveal_row(&LIST, row, first, now);
            }
        }
        ui.tick(now);
        if ui.wants_rows() {
            self.fill(&mut ui, now);
        }
        let at = self.came.value(now);
        self.at.replace(at) != at || ui.needs_frame()
    }

    fn fill(&self, ui: &mut Ui<usize>, now: Instant) {
        let height = ui.theme().button_height;
        let choices = &self.menu.choices;
        let list = ui.list(LIST, choices.len(), height, |at| {
            let row = Group::row().padding(SIDE).padding_y(0.0);
            let row = row.with(Label::new(&*choices[at]).one_line().fill());
            if self.menu.chosen == Some(at) {
                row.with(Label::new("✓"))
            } else {
                row
            }
        });
        let list = list.chosen("", self.row.get());
        let list = if self.place.scrolls {
            list
        } else {
            list.without_bar()
        };
        let card = Group::column().card().padding(PADDING).with(list);
        let all = Group::column().padding(self.place.around).with(card);
        ui.show(all, now);
    }

    fn draw(self: Rc<Self>) -> Result<()> {
        let first = self.window.get().is_invalid();
        if first {
            self.clone().create()?;
        }
        let window = self.window.get();
        if window.is_invalid() {
            return Ok(());
        }
        let place = self.place;
        let at = self.at.get();
        let opacity = (255.0 * at).round() as u8;
        let way = ((1.0 - at) * WAY * place.scale).round() as i32;
        let top = place.top + if place.up { way } else { -way };
        let ui = self.ui.borrow();
        if !first && !ui.needs_frame() {
            // the same picture, somewhere else
            LayeredSurface::set_opacity(window.0, opacity)?;
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
            // SAFETY: the window is ours.
            return unsafe { SetWindowPos(window, None, place.left, top, 0, 0, flags) };
        }
        let mut surface = self.surface.borrow_mut();
        let surface = match &mut *surface {
            Some(surface) => surface,
            none => none.insert(LayeredSurface::new(place.scale * 96.0)?),
        };
        let now = Instant::now();
        surface.draw(
            window.0,
            (place.left, top),
            (place.width as u32, place.height as u32),
            opacity,
            |frame| ui.draw(frame, now),
        )?;
        if first {
            // SAFETY: the window is ours. It gets all clicks, so one outside can close it.
            unsafe {
                let _ = ShowWindow(window, SW_SHOWNA);
                SetCapture(window);
            }
        }
        Ok(())
    }

    fn create(self: Rc<Self>) -> Result<()> {
        register();
        let owner = self.owner;
        let place = self.place;
        let own = Rc::into_raw(self);
        // SAFETY: the window owns `own` from WM_NCCREATE on, and gives it back in WM_NCDESTROY. The names outlive the
        // call.
        unsafe {
            let made = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                POPUP,
                None,
                WS_POPUP,
                place.left,
                place.top,
                place.width,
                place.height,
                Some(owner),
                None,
                Some(instance()),
                Some(own.cast()),
            );
            made.map(|_| ())
        }
    }

    fn close(&self) {
        let window = self.window.get();
        if !window.is_invalid() {
            // SAFETY: the window is ours.
            let _ = unsafe { DestroyWindow(window) };
        }
    }
}

/// The card is the list, and a row lights up in one colour, whether the mouse or the keyboard is on it.
fn of_menu(theme: &Theme) -> Theme {
    let mut theme = theme.clone();
    theme.card = theme.menu;
    theme.card_shadows = theme.menu_shadows.clone();
    theme.card_radius = theme.button_radius + PADDING;
    if theme.row_hover.alpha > 0.0 {
        theme.row_chosen = theme.row_hover;
    }
    theme
}

/// Also in units from the corner of the window, unless it scrolls.
fn place<Id>(window: HWND, menu: &Menu<Id>, button: Area, theme: &Theme) -> (Place, Option<Area>) {
    // SAFETY: a window that is gone gives 0.
    let scale = unsafe { GetDpiForWindow(window) }.max(1) as f32 / 96.0;
    let mut corner = POINT::default();
    // SAFETY: the point outlives the call. For a window that is gone it stays as it is.
    let _ = unsafe { ClientToScreen(window, &mut corner) };
    let pixels = |units: f32| (units * scale).round() as i32;
    let button = RECT {
        left: corner.x + pixels(button.left),
        top: corner.y + pixels(button.top),
        right: corner.x + pixels(button.right),
        bottom: corner.y + pixels(button.bottom),
    };
    let mut screen = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: both outlive the calls.
    unsafe {
        let monitor = MonitorFromRect(&button, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(monitor, &mut screen);
    }
    let format = TextFormat::new(&theme.font, theme.font_size);
    let width = |text: &String| TextLayout::new(text, &format, 1e5, 1e5).metrics().width;
    let widest = menu.choices.iter().map(width).fold(0.0, f32::max);
    let size = (
        widest.ceil() + TICK + 2.0 * (SIDE + PADDING),
        menu.choices.len() as f32 * theme.button_height + 2.0 * PADDING,
    );
    let around = reach(&theme.menu_shadows).max(1.0).ceil();
    let place = fit(button, size, screen.rcWork, scale, around);
    let units = |pixels: i32| pixels as f32 / scale;
    let (left, top) = (units(place.left - corner.x), units(place.top - corner.y));
    let around = place.around;
    let card = Area {
        left: left + around,
        top: top + around,
        right: left + units(place.width) - around,
        bottom: top + units(place.height) - around,
    };
    (place, (!place.scrolls).then_some(card))
}

/// Where one of `count` rows is when all of them can be seen.
pub(crate) fn row(card: Area, row: usize, count: usize) -> Area {
    let height = (card.bottom - card.top - 2.0 * PADDING) / count as f32;
    let top = card.top + PADDING + row as f32 * height;
    Area {
        top,
        bottom: top + height,
        ..card
    }
}

/// Under the button, or above it when there is more room. All but `size` and `around` is in pixels.
fn fit(button: RECT, size: (f32, f32), screen: RECT, scale: f32, around: f32) -> Place {
    let pixels = |units: f32| (units * scale).round() as i32;
    let (gap, edge) = (pixels(GAP), pixels(EDGE));
    let below = screen.bottom - edge - (button.bottom + gap);
    let above = button.top - gap - (screen.top + edge);
    let wanted = pixels(size.1);
    let up = wanted > below && above > below;
    let height = wanted.min(if up { above } else { below }).max(1);
    let width = pixels(size.0).max(button.right - button.left);
    let top = if up {
        button.top - gap - height
    } else {
        button.bottom + gap
    };
    // It ends where the button ends, as in the mock of a settings row.
    let left = (button.right - width)
        .min(screen.right - edge - width)
        .max(screen.left + edge);
    let more = pixels(around);
    Place {
        left: left - more,
        top: top - more,
        width: width + 2 * more,
        height: height + 2 * more,
        around: more as f32 / scale,
        scale,
        scrolls: height < wanted,
        up,
    }
}

const POPUP: windows::core::PCWSTR = w!("PartonMenu");

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: the name is there for as long as the program.
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: POPUP,
                ..Default::default()
            };
            RegisterClassW(&class);
        }
    });
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: the pointer comes from `Popup::create`. The window owns it from WM_NCCREATE to WM_NCDESTROY.
    unsafe {
        if msg == WM_NCCREATE {
            let own = (*(lparam.0 as *const CREATESTRUCTW)).lpCreateParams;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, own as _);
            (*own.cast::<Popup>()).window.set(hwnd);
        }
        let own = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Popup;
        let Some(popup) = own.as_ref() else {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        };
        let point = POINT {
            x: i32::from(lparam.0 as i16),
            y: i32::from((lparam.0 >> 16) as i16),
        };
        let scale = popup.place.scale;
        let units = |at: POINT| (at.x as f32 / scale, at.y as f32 / scale);
        let said = match msg {
            WM_MOUSEMOVE => Said::Moved(units(point)),
            WM_LBUTTONDOWN => Said::Down(units(point)),
            WM_LBUTTONUP => Said::Up(units(point)),
            WM_MOUSEWHEEL => {
                let mut at = point;
                let _ = ScreenToClient(hwnd, &mut at);
                Said::Wheel(units(at), (wparam.0 >> 16) as i16)
            }
            WM_CAPTURECHANGED => Said::Lost,
            // the keyboard stays where it is
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                popup.window.set(HWND::default());
                drop(Rc::from_raw(own));
                return DefWindowProcW(hwnd, msg, wparam, lparam);
            }
            _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
        };
        popup.heard.borrow_mut().push(said);
        LRESULT(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: RECT = RECT {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
    };

    fn at(left: i32, top: i32) -> RECT {
        RECT {
            left,
            top,
            right: left + 100,
            bottom: top + 36,
        }
    }

    /// The card, without the room around it.
    fn card(button: RECT, size: (f32, f32), scale: f32) -> (i32, i32, i32, i32) {
        let place = fit(button, size, SCREEN, scale, 20.0);
        let around = (place.around * scale).round() as i32;
        let (left, top) = (place.left + around, place.top + around);
        let (width, height) = (place.width - 2 * around, place.height - 2 * around);
        (left, top, width, height)
    }

    #[test]
    fn it_is_under_the_button_and_ends_with_it() {
        assert_eq!(
            card(at(500, 100), (200.0, 300.0), 1.0),
            (400, 142, 200, 300)
        );
        // never narrower than the button
        assert_eq!(card(at(500, 100), (60.0, 300.0), 1.0), (500, 142, 100, 300));
        assert_eq!(
            card(at(500, 100), (200.0, 300.0), 1.5),
            (300, 145, 300, 450)
        );
    }

    #[test]
    fn it_stays_on_the_screen() {
        assert_eq!(card(at(20, 100), (200.0, 300.0), 1.0).0, 4);
        assert_eq!(card(at(950, 100), (200.0, 300.0), 1.0).0, 796);
    }

    #[test]
    fn it_opens_where_there_is_more_room() {
        assert_eq!(
            card(at(500, 700), (200.0, 300.0), 1.0),
            (400, 394, 200, 300)
        );
        // too long for both
        assert_eq!(
            card(at(500, 300), (200.0, 900.0), 1.0),
            (400, 342, 200, 454)
        );
        assert_eq!(card(at(500, 500), (200.0, 900.0), 1.0), (400, 4, 200, 490));
        assert!(fit(at(500, 300), (200.0, 900.0), SCREEN, 1.0, 20.0).scrolls);
        assert!(!fit(at(500, 300), (200.0, 300.0), SCREEN, 1.0, 20.0).scrolls);
    }
}
