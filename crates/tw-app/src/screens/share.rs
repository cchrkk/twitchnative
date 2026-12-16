//! "Share": an address as a QR code a phone can scan (Twitch channel, past broadcast or clip).
//! BACK closes it.

use crate::host::TwHost;
use crate::ui;
use plx_machine::machine::{Canon, Cx, Effects, EntryId, FocusKey, GroupId, Handled, LogicalState, Machine, ScreenEvent};
use plx_ui::frame::Budget;
use plx_ui::qr::QrCode;
use plx_ui::screen::{At, Dir, DrawFrame, Focusable, GroupSpec, Placed, RenderStrategy, Screen, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const QR_FRAME: Rect = Rect::new(735.0, 260.0, 450.0, 450.0);

struct State(String);
impl LogicalState for State {
    fn write(&self, c: &mut Canon) {
        c.str(&self.0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

pub struct ShareScreen {
    entry: EntryId,
    url: String,
    title: String,
    qr: Option<QrCode>,
    state: State,
}

impl ShareScreen {
    pub fn new(entry: EntryId, url: String, title: String) -> Self {
        let qr = QrCode::new(&url).ok().map(|mut q| {
            q.prepare(QR_FRAME);
            q
        });
        ShareScreen { entry, url: url.clone(), title, qr, state: State(format!("share:{url}")) }
    }
}

impl Machine<TwHost> for ShareScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, _cx: &Cx<'_, TwHost>, _fx: &mut Effects<'_, TwHost>) -> Handled {
        match ev {
            // BACK is the dispatcher's (it dismisses the surface).
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for ShareScreen {
    fn groups(&self, _cx: &Cx<'_, TwHost>, _out: &mut Vec<GroupSpec>) {}
    fn group_of(&self, _key: &u32, _cx: &Cx<'_, TwHost>) -> Option<GroupId> {
        None
    }
    fn neighbour(&self, _key: FocusKey<u32>, _dir: Dir, _cx: &Cx<'_, TwHost>) -> Step<u32> {
        Step::Edge
    }
    fn place(&self, _key: &u32, _cx: &Cx<'_, TwHost>, _at: At) -> Option<Placed> {
        None
    }
    fn reconcile(&self, want: FocusKey<u32>, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        want
    }
    fn seat(&self, _g: GroupId, _from: Placed, _cx: &Cx<'_, TwHost>) -> FocusKey<u32> {
        FocusKey { entry: self.entry, elem: 0 }
    }
}

impl Screen<TwHost> for ShareScreen {
    fn name(&self) -> &'static str {
        "share"
    }
    fn state(&self) -> &dyn LogicalState {
        &self.state
    }
    fn crumb(&self, _cx: &Cx<'_, TwHost>) -> Option<Cow<'_, str>> {
        None
    }
    fn prepare(&mut self, _b: &mut Budget, _cx: &Cx<'_, TwHost>) {}
    fn draw(&mut self, f: &mut DrawFrame<'_, '_, TwHost>) {
        let p = f.painter;
        let m = f.measure;
        ui::fill(p, Rect::new(0.0, 0.0, 1920.0, 1080.0), 0.0, [0.0, 0.0, 0.0, 0.84]);
        ui::text(p, "Share", 960.0, 70.0, 48, ui::WHITE, ui::ALIGN_CENTER, true);
        ui::text_cut(p, m, &self.title, 960.0, 150.0, 1500.0, 30, ui::DIM, ui::ALIGN_CENTER, false);
        if let Some(qr) = &self.qr {
            ui::fill(p, Rect::new(QR_FRAME.x - 24.0, QR_FRAME.y - 24.0, QR_FRAME.w + 48.0, QR_FRAME.h + 48.0), 20.0, ui::WHITE);
            qr.draw(p, QR_FRAME);
        } else {
            ui::text(p, "Couldn't make a QR code for this link.", 960.0, 460.0, 30, ui::DIM, ui::ALIGN_CENTER, false);
        }
        ui::text_raw(p, &self.url, 960.0, QR_FRAME.y + QR_FRAME.h + 70.0, 30, ui::WHITE, ui::ALIGN_CENTER, true);
        ui::text(p, "Scan the code with your phone, or open the link in a browser.", 960.0, QR_FRAME.y + QR_FRAME.h + 126.0, 26, ui::DIM, ui::ALIGN_CENTER, false);
        ui::text(p, "BACK closes this screen.", 960.0, 1010.0, 24, ui::FAINT, ui::ALIGN_CENTER, false);
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
