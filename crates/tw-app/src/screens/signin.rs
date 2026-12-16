//! Sign in to Twitch with the device code (twitch.tv/activate): shows the code and a QR code,
//! polls on a worker thread and closes itself once the account is linked.

use crate::host::{AppFx, Msg, SignIn, TwHost};
use crate::ui;
use plx_machine::machine::{
    Canon, Cx, Edge, Effects, EntryId, FocusKey, Fx, GroupId, Handled, InputEvent, InputKind, Key, LogicalState, Machine, NavOp, ScreenEvent,
};
use plx_ui::frame::Budget;
use plx_ui::qr::QrCode;
use plx_ui::screen::{At, Dir, DrawFrame, Focusable, GroupSpec, Placed, RenderStrategy, Screen, Step};
use plx_ui::Rect;
use std::borrow::Cow;

const QR_FRAME: Rect = Rect::new(1180.0, 300.0, 460.0, 460.0);

struct State(String);
impl LogicalState for State {
    fn write(&self, c: &mut Canon) {
        c.str(&self.0);
    }
    fn probe(&self, out: &mut String) {
        out.push_str(&self.0);
    }
}

pub struct SignInScreen {
    entry: EntryId,
    qr: Option<(String, QrCode)>,
    started: bool,
    left: bool,
    state: State,
}

impl SignInScreen {
    pub fn new(entry: EntryId) -> Self {
        SignInScreen { entry, qr: None, started: false, left: false, state: State("signin".into()) }
    }

    fn leave_when_done(&mut self, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) {
        if self.left {
            return;
        }
        if let SignIn::Done(name) = &cx.views.signin {
            self.left = true;
            let msg = crate::i18n::trf("Signed in as {}", &[name]);
            fx.push(Fx::App(AppFx::Toast(msg)));
            fx.push(Fx::Nav(NavOp::Pop));
        }
    }
}

impl Machine<TwHost> for SignInScreen {
    type Ev = ScreenEvent<TwHost>;
    fn step(&mut self, ev: &Self::Ev, cx: &Cx<'_, TwHost>, fx: &mut Effects<'_, TwHost>) -> Handled {
        match ev {
            ScreenEvent::Mount => {
                if !cx.views.store.signed_in {
                    self.started = true;
                    fx.push(Fx::App(AppFx::SignInStart));
                }
                Handled::Yes
            }
            ScreenEvent::Unmount => {
                fx.push(Fx::App(AppFx::SignInCancel));
                Handled::Yes
            }
            ScreenEvent::Async(_, Msg::SignIn) => {
                self.leave_when_done(cx, fx);
                fx.invalidate(plx_machine::present::Provenance::Lifecycle);
                Handled::Yes
            }
            ScreenEvent::Tick(_) => {
                self.leave_when_done(cx, fx);
                Handled::Yes
            }
            ScreenEvent::Input(InputEvent { kind: InputKind::Key { key: Key::Ok, edge: Edge::Down, .. }, .. }) => {
                if cx.views.store.signed_in {
                    // Already signed in: nothing to start.
                } else if !self.started || matches!(cx.views.signin, SignIn::Failed(_)) || matches!(cx.views.signin, SignIn::Idle) {
                    self.started = true;
                    fx.push(Fx::App(AppFx::SignInStart));
                    fx.invalidate(plx_machine::present::Provenance::Input);
                }
                Handled::Yes
            }
            ScreenEvent::Input(_) => Handled::No,
            _ => Handled::Yes,
        }
    }
}

impl Focusable<TwHost> for SignInScreen {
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

impl Screen<TwHost> for SignInScreen {
    fn name(&self) -> &'static str {
        "signin"
    }
    fn state(&self) -> &dyn LogicalState {
        &self.state
    }
    fn crumb(&self, _cx: &Cx<'_, TwHost>) -> Option<Cow<'_, str>> {
        None
    }
    fn prepare(&mut self, _b: &mut Budget, cx: &Cx<'_, TwHost>) {
        if let SignIn::Code { user_code, url } = &cx.views.signin {
            let link = if url.contains('?') { format!("{url}&user_code={}", user_code.replace(' ', "")) } else { format!("{url}?user_code={}", user_code.replace(' ', "")) };
            if self.qr.as_ref().is_none_or(|q| q.0 != link) {
                self.qr = QrCode::new(&link).ok().map(|mut q| {
                    q.prepare(QR_FRAME);
                    (link, q)
                });
            }
        }
    }
    fn draw(&mut self, f: &mut DrawFrame<'_, '_, TwHost>) {
        let p = f.painter;
        let m = f.measure;
        let cx = f.cx;
        super::common::logo(p, 120.0, 90.0);
        ui::text(p, "Sign in to Twitch", 120.0, 200.0, 56, ui::WHITE, ui::ALIGN_LEFT, true);
        if cx.views.store.signed_in && !self.started {
            let who = cx.views.store.account.clone().unwrap_or_default();
            ui::text_raw(p, &crate::i18n::trf("Signed in as {}", &[&who]), 120.0, 330.0, 38, ui::DIM, ui::ALIGN_LEFT, false);
            ui::text(p, "BACK returns to the app.", 120.0, 400.0, 30, ui::FAINT, ui::ALIGN_LEFT, false);
            return;
        }
        match &cx.views.signin {
            SignIn::Idle | SignIn::Starting => {
                ui::text(p, "Getting a code…", 120.0, 330.0, 36, ui::DIM, ui::ALIGN_LEFT, false);
                ui::spinner(p, cx.views.now_ms, 1500.0, 500.0);
            }
            SignIn::Code { user_code, url } => {
                ui::text(p, "1.  On your phone or computer, go to", 120.0, 320.0, 34, ui::DIM, ui::ALIGN_LEFT, false);
                ui::text_raw(p, &url.replace("https://", "").replace("http://", ""), 180.0, 376.0, 46, ui::WHITE, ui::ALIGN_LEFT, true);
                ui::text(p, "2.  Enter this code", 120.0, 472.0, 34, ui::DIM, ui::ALIGN_LEFT, false);
                let box_ = Rect::new(170.0, 532.0, 760.0, 150.0);
                ui::fill(p, box_, 22.0, [1.0, 1.0, 1.0, 0.10]);
                ui::text_raw(p, user_code, box_.x + box_.w / 2.0, box_.y + 34.0, 76, ui::WHITE, ui::ALIGN_CENTER, true);
                ui::text(p, "Or scan the code with your phone", 120.0, 740.0, 30, ui::FAINT, ui::ALIGN_LEFT, false);
                ui::text(p, "Waiting for you to approve…", 120.0, 800.0, 30, ui::FAINT, ui::ALIGN_LEFT, false);
                if let Some((_, qr)) = &self.qr {
                    ui::fill(p, Rect::new(QR_FRAME.x - 20.0, QR_FRAME.y - 20.0, QR_FRAME.w + 40.0, QR_FRAME.h + 40.0), 20.0, ui::WHITE);
                    qr.draw(p, QR_FRAME);
                }
                ui::text(p, "BACK leaves this screen.", 120.0, 980.0, 26, ui::FAINT, ui::ALIGN_LEFT, false);
            }
            SignIn::Done(name) => {
                ui::text_raw(p, &crate::i18n::trf("Signed in as {}", &[name]), 120.0, 330.0, 40, ui::WHITE, ui::ALIGN_LEFT, false);
            }
            SignIn::Failed(e) => {
                ui::text(p, "Sign-in didn't work.", 120.0, 330.0, 40, ui::WHITE, ui::ALIGN_LEFT, false);
                let lines = ui::wrap_lines(m, e, 1600.0, 28, false, 3);
                for (i, l) in lines.iter().enumerate() {
                    ui::text_cut(p, m, l, 120.0, 395.0 + i as f32 * 38.0, 1660.0, 28, ui::FAINT, ui::ALIGN_LEFT, false);
                }
                ui::text(p, "Press OK to try again.", 120.0, 540.0, 30, ui::DIM, ui::ALIGN_LEFT, false);
            }
        }
    }
    fn render(&self) -> RenderStrategy {
        RenderStrategy::Page
    }
}
