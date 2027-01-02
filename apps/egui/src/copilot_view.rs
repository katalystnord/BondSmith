//! How the copilot looks: the chat with its composer, and the providers. After the drawer and the
//! AI workspace of BondSmith's desktop program.

use bondsmith_ai::{ProviderAuthStatus, ProviderKind};
use egui::{Align, Color32, Key, Layout, Modifiers, Stroke, Ui, vec2};

use crate::app::{BondSmith, Mode};
use crate::copilot::{MOST_PICTURES, Page, Said, Who, ready, review, tidy};
use crate::icons;
use crate::models;
use crate::prose;
use crate::shell::{Do, NOT_YET};
use crate::theme::{self, Extra, Face, Look, button, button_with, icon_button, small, title};

const DRAFT: &str = "Draft a clean publication-style reaction scheme on the canvas around the active compound using build_reaction_scheme: reactant to product with reagents above the arrow and conditions below. Keep it to one row.";
const SITE: &str = "Identify the most reactive site of the active structure and highlight it with style_and_annotate_scene (one colored atom badge plus a short callout). Briefly explain the reasoning.";
const CHECK: &str = "Use inspect_study to find the loaded 1D NMR experiment, then run check_nmr_structure_consistency against the active structure. Summarize matched regions, solvent peaks and discrepancies, and state that shift windows are heuristic checks.";
const WRITE: &str = "Write an Experimental Section entry for the active compound with draft_experimental_section, including calculated HRMS (ESI) [M+H]+ and [M+Na]+ values.";
const EMPTY: &str = "Ask about the active compound, attach a whiteboard photo, draft a scheme, check an NMR spectrum, or type /compact to condense context. Masses, InChIKeys and peaks come from BondSmith's own tools.";
const NOTE_56: &str = "Note: Claude 5.6 (and latest aliases) can trigger extra warnings on routine chemistry or biology prompts.";

/// What a click in a message asks for.
enum Wish {
    Cite(prose::Cited),
    Undo,
    TakeHeld(usize),
    Draw,
}

fn boxed<T>(ui: &mut Ui, fill: Color32, line: Color32, inside: impl FnOnce(&mut Ui) -> T) -> T {
    let frame = egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, line)).corner_radius(8);
    frame
        .inner_margin(9.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            inside(ui)
        })
        .inner
}

fn words(text: impl Into<String>, size: f32, ink: Color32) -> egui::Label {
    egui::Label::new(Face::Regular.text(text, size, ink)).wrap()
}

impl BondSmith {
    /// As a workspace of its own.
    pub(crate) fn copilot_space(&mut self, ui: &mut Ui, free: bool) {
        let room = ui.available_rect_before_wrap();
        let wide = (room.width() - 32.0).min(980.0);
        let middle = egui::Rect::from_center_size(room.center(), vec2(wide, room.height() - 20.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(middle), |ui| self.copilot(ui, free, false));
    }

    /// The whole of it, in the room that there is.
    pub(crate) fn copilot(&mut self, ui: &mut Ui, free: bool, beside: bool) {
        let ctx = ui.ctx().clone();
        self.copilot.wake(&ctx);
        ui.spacing_mut().item_spacing = vec2(6.0, 7.0);
        ui.horizontal(|ui| {
            ui.set_height(26.0);
            let heading = if beside { "AI & MCP" } else { "AI Chemistry Copilot & MCP" };
            ui.label(Face::Bold.text(heading, if beside { 13.0 } else { 15.0 }, theme::text()));
            if let Some((since, _)) = self.copilot.busy() {
                let text = format!("Working \u{b7} {:.1} s", since.as_secs_f32());
                ui.label(Face::Medium.text(text, 11.0, theme::primary_ink()));
                // The time goes on.
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if beside {
                    let r = icon_button(ui, icons::CLOSE, "Close AI panel", vec2(24.0, 24.0), false);
                    if r.on_hover_text("Close (Esc)").clicked() {
                        self.copilot.beside = false;
                    }
                } else if button(ui, "Draw Canvas \u{2192}", Look::plain()).clicked() {
                    self.go(Mode::Draw);
                }
            });
        });
        ui.horizontal(|ui| {
            for (page, name) in [(Page::Assistant, "Assistant"), (Page::Providers, "Providers")] {
                if theme::toggle(ui, name, self.copilot.page == page).clicked() {
                    self.copilot.page = page;
                }
            }
            let hub = ui.add_enabled_ui(false, |ui| theme::toggle(ui, "MCP Hub", false)).inner;
            hub.on_disabled_hover_text(NOT_YET);
        });
        ui.separator();
        if let Some(trouble) = &self.copilot.trouble {
            ui.add(words(trouble.as_str(), 11.0, theme::error()));
        }
        ui.add_enabled_ui(free, |ui| match self.copilot.page {
            Page::Assistant => self.assistant(ui, &ctx),
            Page::Providers => self.providers(ui, &ctx),
        });
    }

    fn assistant(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.strip(ui);
        self.quick_actions(ui);
        self.sign_in_card(ui, ctx);
        egui::Panel::bottom("composer")
            .frame(egui::Frame::new().inner_margin(egui::Margin { top: 7, ..Default::default() }))
            .show_separator_line(false)
            .show(ui, |ui| self.composer(ui, ctx));
        let file = self.file_id();
        let mut wish = None;
        let area = egui::ScrollArea::vertical().id_salt(("chat", file)).stick_to_bottom(true);
        area.auto_shrink(false).show(ui, |ui| {
            let chat = self.copilot.chat(file);
            if chat.is_empty() {
                ui.add_space(20.0);
                ui.add(words(EMPTY, 12.5, theme::ink2()));
                let (kind, s) = (self.copilot.kind(), &self.copilot.settings);
                let to = if models::stays_here(kind, s) {
                    format!("What you ask is answered on this computer, by {}.", models::title(kind))
                } else {
                    format!(
                        "With a question go the structure, its properties and the spectrum on screen to the provider: {}.",
                        models::title(kind)
                    )
                };
                ui.add(words(to, 11.5, theme::gray()));
            }
            let busy = self.copilot.busy().filter(|_| self.copilot.writes_in(file));
            for (i, said) in chat.iter().enumerate().filter(|(_, s)| !s.hidden) {
                let doing = busy.as_ref().filter(|_| i + 1 == chat.len());
                let doing = doing.map(|(t, what)| format!("{what} \u{b7} {:.1} s", t.as_secs_f32()));
                let undo = self.is_last_step(said);
                if let Some(w) = ui.push_id(i, |ui| message(ui, said, doing, undo, i)).inner {
                    wish = Some(w);
                }
            }
        });
        match wish {
            Some(Wish::Cite(c)) => self.show_cited(&c),
            Some(Wish::Undo) => self.undo_copilot(),
            Some(Wish::TakeHeld(i)) => self.take_held(i),
            Some(Wish::Draw) => self.go(Mode::Draw),
            None => {}
        }
    }

    /// Who answers.
    fn strip(&mut self, ui: &mut Ui) {
        let (file, kind) = (self.file_id(), self.copilot.kind());
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Change", Look::link()).clicked() {
                    self.copilot.page = Page::Providers;
                }
                if !self.copilot.chat(file).is_empty()
                    && button(ui, "Clear", Look::link()).on_hover_text("Clear this chat").clicked()
                {
                    self.copilot.clear(file);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(Face::Semibold.text(models::title(kind), 12.0, theme::text()));
                    let (text, ink) = if models::stays_here(kind, &self.copilot.settings) {
                        ("100% Local Offline", theme::ok())
                    } else if models::is_cli(kind) {
                        ("Subscription CLI", theme::primary_ink())
                    } else {
                        ("Direct HTTPS", theme::ink2())
                    };
                    theme::badge(ui, text, Face::Semibold.size(10.0), ink, ink);
                    let model = models::shown(kind, &self.copilot.settings);
                    ui.add(egui::Label::new(Face::Mono.text(model, 10.5, theme::gray())).truncate());
                });
            });
        });
        if models::is_56(kind, models::saved(kind, &self.copilot.settings)) {
            let to = self.note_56(ui);
            if let Some(model) = to
                && let Err(e) = self.copilot.change(|s| models::set(kind, model, s))
            {
                self.error = Some(e);
            }
        }
    }

    /// The desktop program says this of these models. Gives the model that was chosen in their place.
    fn note_56(&self, ui: &mut Ui) -> Option<&'static str> {
        let mut to = None;
        boxed(ui, theme::tint(), theme::tint_line(), |ui| {
            ui.add(words(NOTE_56, 11.0, theme::ink2()));
            ui.horizontal(|ui| {
                for (name, id) in
                    [("Use Sonnet 5.5", "claude-sonnet-5-5"), ("Use Opus 5.5", "claude-opus-5-5")]
                {
                    if button(ui, name, Look::chip()).clicked() {
                        to = Some(id);
                    }
                }
            });
        });
        to
    }

    fn quick_actions(&mut self, ui: &mut Ui) {
        let can = self.copilot.busy().is_none() && self.copilot.is_ready();
        let (mut ask, mut case) = (None, false);
        let gap = vec2(5.0, 5.0);
        let isomers = |ui: &mut Ui| {
            button(ui, "Rank Isomers (CASE)", Look::chip()).on_hover_text(Do::Case.name()).clicked()
        };
        // All of the row is enabled or not: a part of it would not go over to the next line.
        ui.add_enabled_ui(can, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = gap;
                for (name, text) in [
                    ("Draft Reaction Scheme", DRAFT),
                    ("Highlight Reactive Site", SITE),
                    ("Check NMR vs Structure", CHECK),
                    ("Experimental & HRMS Text", WRITE),
                ] {
                    if button(ui, name, Look::chip()).on_hover_text(text).clicked() {
                        ask = Some(text.to_owned());
                    }
                }
                if button(ui, "Review Structure & Warnings", Look::chip()).clicked() {
                    ask = Some(review(&self.engine, None));
                }
                if can {
                    case = isomers(ui);
                }
            });
        });
        // That needs no provider.
        if !can {
            case = isomers(ui);
        }
        if case {
            self.run_command(Do::Case, &ui.ctx().clone());
        }
        if let Some(text) = ask {
            self.send(&text, false);
        }
    }

    /// When nobody can answer yet, or a sign-in goes on.
    fn sign_in_card(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        self.waiting_card(ui, ctx);
        if self.copilot.looking && self.copilot.found.is_none() {
            ui.label(small("Looking which providers are on this computer..."));
        }
        if self.copilot.is_ready() || self.copilot.signing.is_some() {
            return;
        }
        let kind = self.copilot.kind();
        let name = models::short(kind);
        let out = self.copilot.of(kind).is_some_and(|p| p.auth_status == ProviderAuthStatus::SignedOut);
        let other =
            self.copilot.found.as_ref().and_then(|all| all.iter().find(|p| p.kind != kind && ready(p)));
        let other = other.map(|p| (p.kind, p.account_hint.clone()));
        boxed(ui, theme::tint(), theme::tint_line(), |ui| {
            let head = if out {
                format!("Sign in to {name} to start")
            } else {
                format!("{name} isn't connected yet")
            };
            ui.label(Face::Semibold.text(head, 12.0, theme::text()));
            let text = match &other {
                _ if out => {
                    "Uses the subscription that you have. The sign-in opens in the browser.".to_owned()
                }
                Some((k, hint)) => {
                    let hint = hint.as_ref().map(|h| format!(" ({h})")).unwrap_or_default();
                    format!("{} can be used at once{hint}.", models::short(*k))
                }
                None => "Connect Claude, ChatGPT/Codex, Gemini, Ollama, or an API key.".into(),
            };
            ui.add(words(text, 11.5, theme::ink2()));
            ui.horizontal_wrapped(|ui| {
                if out
                    && models::is_cli(kind)
                    && button(ui, &format!("Sign in with {name}"), Look::main()).clicked()
                {
                    self.copilot.sign_in(kind, ctx);
                }
                if let Some((k, _)) = other
                    && button(ui, &format!("Use {} (Connected)", models::short(k)), Look::main()).clicked()
                {
                    let model = models::saved(k, &self.copilot.settings).to_owned();
                    let model = if model.is_empty() { models::DEFAULT.into() } else { model };
                    self.hand_over(Some((k, model)), None);
                }
                if button(ui, "All Providers", Look::plain()).clicked() {
                    self.copilot.page = Page::Providers;
                }
            });
        });
    }

    fn waiting_card(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some((kind, result)) = self.copilot.signing.clone() else { return };
        let mut stop = false;
        boxed(ui, theme::tint(), theme::tint_line(), |ui| {
            let head = format!("Waiting for the {} sign-in...", models::short(kind));
            ui.label(Face::Semibold.text(head, 12.0, theme::text()));
            if let Some(r) = &result {
                ui.add(words(tidy(&r.message), 11.5, theme::ink2()));
                if !r.command_hint.is_empty() {
                    ui.label(Face::Mono.text(&r.command_hint, 11.0, theme::text()));
                }
            }
            ui.horizontal(|ui| {
                let url = result.as_ref().and_then(|r| r.verification_url.clone());
                if let Some(url) = url.filter(|u| u.starts_with("https://"))
                    && button(ui, "Open Login Page", Look::main()).on_hover_text(&url).clicked()
                {
                    ctx.open_url(egui::OpenUrl::new_tab(url));
                }
                stop = button(ui, "Cancel", Look::plain()).clicked();
            });
        });
        if stop {
            self.copilot.stop_signing();
        }
    }

    fn composer(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let file = self.file_id();
        let busy = self.copilot.busy().is_some();
        if let Some(kind) = self.copilot.switching {
            self.switcher(ui, kind);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let usage = self.copilot.usage(file);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can = !busy && self.copilot.chat(file).len() >= 2;
                let r = ui.add_enabled_ui(can, |ui| button(ui, "Compact", Look::link())).inner;
                let tip =
                    "Sum up the chat so far, so that less goes along with each question. Or type /compact";
                if r.on_hover_text(tip).clicked() {
                    self.hand_over(None, None);
                }
                let ink = if usage.should_recommend_compact { theme::warning() } else { theme::gray() };
                let r = ui.label(Face::Mono.text(format!("{}% ctx", usage.fill_pct.round()), 10.5, ink));
                r.on_hover_text(format!(
                    "About {} of {} tokens that the model can take",
                    usage.estimated_tokens, usage.context_limit
                ));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let kind = self.copilot.kind();
                    let model = models::shown(kind, &self.copilot.settings);
                    let name = format!("{} \u{b7} {model}", models::short(kind));
                    let look = Look { size: 11.0, high: 22.0, radius: 11, ..Look::plain() };
                    let x = Extra { menu: true, dot: Some(theme::ok()), ..Extra::default() };
                    let r = ui.add_enabled_ui(!busy, |ui| button_with(ui, &name, look, x)).inner;
                    if r.on_hover_text("Another model, or hand the chat over to another provider").clicked() {
                        self.copilot.switching = self.copilot.switching.is_none().then_some(kind);
                    }
                });
            });
        });
        let mut gone = None;
        if !self.copilot.pictures.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for (i, p) in self.copilot.pictures.iter().enumerate() {
                    let x = Extra { icon: Some(icons::CLOSE), ..Extra::default() };
                    if button_with(ui, &p.name, Look::chip(), x)
                        .on_hover_text("Take this picture off")
                        .clicked()
                    {
                        gone = Some(i);
                    }
                }
            });
        }
        if let Some(i) = gone {
            self.copilot.pictures.remove(i);
        }
        ui.horizontal_top(|ui| {
            let room = self.copilot.pictures.len() < MOST_PICTURES;
            let r = ui
                .add_enabled_ui(!busy && room, |ui| button(ui, "Img", Look { high: 44.0, ..Look::plain() }));
            if r.inner
                .on_hover_text("Attach a picture of a whiteboard or figure (PNG, JPEG or WebP)")
                .clicked()
            {
                self.ask_picture();
            }
            let id = ui.make_persistent_id("question");
            // Enter sends, and with Shift begins a new line.
            let here = ui.memory(|m| m.has_focus(id));
            let enter = here && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            let escape = here && ui.input(|i| i.key_pressed(Key::Escape));
            let hint = "Ask BondSmith AI or paste an image";
            let field = egui::TextEdit::multiline(&mut self.copilot.draft).id(id).desired_rows(2);
            let field = field.hint_text(hint).font(Face::Regular.size(12.5)).margin(vec2(8.0, 6.0));
            let r = egui::ScrollArea::vertical()
                .max_height(130.0)
                .max_width(ui.available_width() - 62.0)
                .show(ui, |ui| ui.add(field.desired_width(f32::INFINITY)))
                .inner;
            if std::mem::take(&mut self.copilot.to_draft) {
                r.request_focus();
            }
            if here {
                self.paste_picture(ctx);
            }
            if escape {
                self.copilot.beside = false;
            }
            let high = Look { high: 44.0, ..Look::main() };
            if busy {
                if button(ui, "Stop", Look { high: 44.0, ..Look::plain() }).clicked() {
                    self.copilot.stop();
                }
                return;
            }
            let c = &self.copilot;
            let can = c.is_ready() && !(c.draft.trim().is_empty() && c.pictures.is_empty());
            let sent = ui.add_enabled_ui(can, |ui| button(ui, "Send", high)).inner.clicked();
            if sent || enter && can {
                let text = self.copilot.draft.clone();
                self.send(&text, true);
                self.copilot.to_draft = true;
            }
        });
    }

    /// Providers and models to go on with.
    fn switcher(&mut self, ui: &mut Ui, kind: ProviderKind) {
        let mut to = None;
        boxed(ui, theme::panel(), theme::line(), |ui| {
            ui.horizontal(|ui| {
                title(ui, "Go on with");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, icons::CLOSE, "Close models", vec2(18.0, 18.0), false).clicked() {
                        self.copilot.switching = None;
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                for (k, ..) in models::ALL {
                    if theme::toggle(ui, models::short(k), k == kind).clicked() {
                        self.copilot.switching = Some(k);
                    }
                }
            });
            let can = self.copilot.found.is_none() || self.copilot.of(kind).is_some_and(ready);
            if !can {
                ui.horizontal(|ui| {
                    ui.label(small(format!("{} isn't connected yet.", models::short(kind))));
                    if button(ui, "Set It Up...", Look::link()).clicked() {
                        self.copilot.fill(kind);
                        (self.copilot.page, self.copilot.switching) = (Page::Providers, None);
                    }
                });
            }
            let now =
                (self.copilot.kind() == kind).then(|| models::saved(kind, &self.copilot.settings).to_owned());
            egui::ScrollArea::vertical().id_salt("models").max_height(170.0).show(ui, |ui| {
                ui.add_enabled_ui(can, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    for m in self.copilot.choices(kind).iter().filter(|m| m.id != models::CUSTOM) {
                        let on = now
                            .as_deref()
                            .is_some_and(|n| n == m.id || n.is_empty() && m.id == models::DEFAULT);
                        let look = if on { Look::option_on() } else { Look::option() };
                        ui.horizontal(|ui| {
                            if button_with(ui, &m.label, look, Extra { on, ..Extra::default() }).clicked() {
                                to = Some((kind, m.id.clone()));
                            }
                            ui.label(Face::Semibold.text(&m.badge, 10.0, theme::primary_ink()));
                            ui.add(egui::Label::new(small(&m.about)).truncate());
                        });
                    }
                });
            });
        });
        if to.is_some() {
            self.copilot.switching = None;
            self.hand_over(to, None);
        }
    }

    fn providers(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        if self.copilot.form.kind.is_none() && !self.copilot.looking {
            self.copilot.fill(self.copilot.kind());
        }
        egui::ScrollArea::vertical().id_salt("providers").auto_shrink(false).show(ui, |ui| {
            if self.copilot.banner {
                boxed(ui, theme::tint(), theme::tint_line(), |ui| {
                    ui.add(words("Connect a provider first. Your question is kept.", 12.0, theme::text()));
                    if button(ui, "Back to Prompt", Look::plain()).clicked() {
                        (self.copilot.banner, self.copilot.page) = (false, Page::Assistant);
                    }
                });
            }
            self.waiting_card(ui, ctx);
            ui.add(words("Bring your own subscription or key. Keys stay local (0600).", 11.5, theme::gray()));
            ui.horizontal(|ui| {
                let busy = self.copilot.testing;
                let name = if busy { "Testing..." } else { "Test Connection" };
                let r = ui.add_enabled_ui(!busy, |ui| button(ui, name, Look::plain())).inner;
                if r.on_hover_text("Tests the provider that is in use. No model is asked anything").clicked()
                {
                    self.copilot.test(ctx);
                }
                let busy = self.copilot.looking;
                let name = if busy { "Detecting..." } else { "Refresh" };
                if ui.add_enabled_ui(!busy, |ui| button(ui, name, Look::plain())).inner.clicked() {
                    self.copilot.look(ctx);
                }
            });
            if let Some(t) = &self.copilot.tested {
                let (name, ink) =
                    if t.ok { ("Connected", theme::ok()) } else { ("Check Failed", theme::warning()) };
                boxed(ui, theme::raised(), ink, |ui| {
                    ui.label(Face::Semibold.text(format!("{name} \u{b7} {} ms", t.latency_ms), 11.5, ink));
                    ui.add(words(tidy(&t.summary), 11.5, theme::text()));
                });
            }
            for (kind, name, about) in models::ALL {
                ui.push_id(name, |ui| self.provider(ui, ctx, kind, name, about));
            }
        });
    }

    fn provider(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: ProviderKind, name: &str, about: &str) {
        let active = self.copilot.kind() == kind;
        let chosen = self.copilot.form.kind == Some(kind);
        let found = self.copilot.of(kind).cloned();
        let line = if chosen { theme::primary() } else { theme::line() };
        boxed(ui, theme::raised(), line, |ui| {
            ui.spacing_mut().item_spacing.y = 5.0;
            ui.horizontal(|ui| {
                let look = Look {
                    font: Face::Semibold,
                    size: 12.5,
                    ink: theme::text(),
                    pad: vec2(2.0, 0.0),
                    ..Look::option()
                };
                if button_with(ui, name, look, Extra { on: chosen, ..Extra::default() }).clicked() {
                    if chosen {
                        self.copilot.form.kind = None;
                        // None would be filled in again at once.
                        self.copilot.fill(self.copilot.kind());
                    } else {
                        self.copilot.fill(kind);
                    }
                }
                if active {
                    theme::badge(
                        ui,
                        "Active",
                        Face::Semibold.size(10.0),
                        theme::primary_ink(),
                        theme::tint_line(),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let (text, ink) = self.status(kind);
                    ui.add(egui::Label::new(Face::Medium.text(text, 11.0, ink)).truncate());
                });
            });
            let detail = found.as_ref().map(|p| tidy(&p.detail)).filter(|d| !d.is_empty());
            ui.add(words(detail.as_deref().unwrap_or(about), 11.0, theme::gray()));
            if let Some(p) = &found {
                let wait = self.copilot.signing.is_some();
                if p.auth_status == ProviderAuthStatus::SignedOut && p.cli_login_supported {
                    let name = format!("Sign in with {}", models::short(kind));
                    if ui.add_enabled_ui(!wait, |ui| button(ui, &name, Look::main())).inner.clicked() {
                        self.copilot.sign_in(kind, ctx);
                    }
                }
                if p.auth_status == ProviderAuthStatus::NotInstalled
                    && let Some(hint) = &p.install_hint
                {
                    ui.horizontal(|ui| {
                        if button(ui, "Copy Install", Look::link()).clicked() {
                            ctx.copy_text(hint.clone());
                        }
                        ui.add(egui::Label::new(Face::Mono.text(hint, 10.5, theme::text())).truncate());
                    });
                }
            }
            if chosen {
                self.form(ui, ctx, kind);
            }
        });
    }

    fn status(&self, kind: ProviderKind) -> (String, Color32) {
        use ProviderAuthStatus as S;
        let (good, bad) = (theme::ok(), theme::gray());
        let key = self.copilot.key(kind).is_some();
        let Some(p) = self.copilot.of(kind) else {
            return if key { ("Key saved".into(), good) } else { (String::new(), bad) };
        };
        let (text, ink) = match p.auth_status {
            S::SignedIn => match &p.account_hint {
                Some(h) => return (format!("Connected \u{b7} {h}"), good),
                None => ("Connected", good),
            },
            S::SignedOut => ("Sign in", theme::warning()),
            S::NotInstalled => ("Not installed", bad),
            S::LocalRunning => ("Local ready", good),
            S::LocalStopped => ("Not running", bad),
            S::DesktopOnly => ("Not on this computer", bad),
            _ if key => ("Key saved", good),
            _ if models::has_key(kind) && p.available && p.mode == "local_server" => ("Local ready", good),
            _ if models::has_key(kind) => ("No key", bad),
            _ if p.available => ("Installed", good),
            _ => ("Not found", bad),
        };
        (text.into(), ink)
    }

    fn form(&mut self, ui: &mut Ui, ctx: &egui::Context, kind: ProviderKind) {
        theme::rule(ui);
        let all = self.copilot.choices(kind);
        let label = |m: &models::Model| {
            if m.badge.is_empty() { m.label.clone() } else { format!("{} ({})", m.label, m.badge) }
        };
        ui.horizontal(|ui| {
            title(ui, "Model");
            if self.copilot.kind() == kind
                && button(ui, "Models", Look::link())
                    .on_hover_text("Ask the provider which models it has")
                    .clicked()
            {
                self.copilot.list_models(ctx);
            }
        });
        let now = all.iter().find(|m| m.id == self.copilot.form.model);
        let shown = now.map_or_else(|| self.copilot.form.model.clone(), label);
        egui::ComboBox::from_id_salt("model")
            .width(ui.available_width() - 8.0)
            .truncate()
            .selected_text(shown)
            .show_ui(ui, |ui| {
                for m in &all {
                    ui.selectable_value(&mut self.copilot.form.model, m.id.clone(), label(m))
                        .on_hover_text(&m.about);
                }
            });
        let form = &mut self.copilot.form;
        let field = |ui: &mut Ui, text: &mut String, hint: &str, hide: bool| {
            let edit = egui::TextEdit::singleline(text).desired_width(f32::INFINITY).margin(vec2(8.0, 5.0));
            ui.add(edit.hint_text(hint).password(hide).font(Face::Mono.size(11.5)));
        };
        if form.model == models::CUSTOM {
            field(ui, &mut form.custom, "Exact name of the model", false);
        }
        if models::is_56(kind, &form.model)
            && let Some(model) = self.note_56(ui)
        {
            self.copilot.form.model = model.into();
        }
        let form = &mut self.copilot.form;
        if models::has_url(kind) {
            title(ui, "Base URL (optional)");
            let usual = if kind == ProviderKind::OllamaLocal {
                "http://127.0.0.1:11434"
            } else {
                "https://api.openai.com/v1"
            };
            field(ui, &mut form.url, usual, false);
            if kind == ProviderKind::OpenAiCompatibleApi {
                ui.horizontal(|ui| {
                    for (name, url) in [
                        ("OpenAI", "https://api.openai.com/v1"),
                        ("OpenRouter", "https://openrouter.ai/api/v1"),
                        ("LM Studio", "http://localhost:1234/v1"),
                    ] {
                        if button(ui, name, Look::chip()).on_hover_text(url).clicked() {
                            form.url = url.into();
                        }
                    }
                });
            }
        }
        let mut forget = false;
        if models::has_key(kind) {
            let saved = self.copilot.key(kind);
            ui.horizontal(|ui| {
                title(ui, "API key");
                if let Some(k) = &saved {
                    ui.label(Face::Mono.text(format!("saved: {k}"), 10.5, theme::gray()));
                    forget = button(ui, "Clear Key", Look::link()).clicked();
                }
            });
            let hint = if saved.is_some() { "Leave blank to keep the saved key" } else { "Paste API key" };
            field(ui, &mut self.copilot.form.key, hint, true);
        }
        let save = button(ui, "Save & Use", Look::main()).clicked();
        if save || forget {
            if forget {
                self.copilot.form.key.clear();
            }
            match self.copilot.save_form(forget) {
                Ok(()) => {
                    self.message = format!("{name} answers from now on", name = models::short(kind));
                    self.copilot.look(ctx);
                }
                Err(e) => self.error = Some(e),
            }
        }
    }
}

fn message(ui: &mut Ui, said: &Said, doing: Option<String>, undo: bool, at: usize) -> Option<Wish> {
    let mut wish = None;
    match said.who {
        Who::User => {
            let most = ui.available_width() * 0.85;
            let text = Face::Regular.size(12.5);
            let text = ui.painter().layout(said.text.clone(), text, theme::text(), most - 20.0);
            let side = (ui.available_width() - text.size().x - 20.0).max(0.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(if said.pictures.is_empty() { side } else { side.min(most * 0.6) });
                let frame =
                    egui::Frame::new().fill(theme::tint()).stroke(Stroke::new(1.0, theme::tint_line()));
                frame.corner_radius(8).inner_margin(9.0).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.add(words(&said.text, 12.5, theme::text()));
                        for p in &said.pictures {
                            ui.label(small(&p.name));
                        }
                    });
                });
            });
        }
        Who::Error => boxed(ui, theme::raised(), theme::error(), |ui| {
            ui.add(words(tidy(&said.text), 12.0, theme::error()));
        }),
        Who::Assistant => boxed(ui, theme::panel(), theme::line(), |ui| {
            if !said.badge.is_empty() {
                theme::badge(
                    ui,
                    &said.badge,
                    Face::Semibold.size(10.0),
                    theme::primary_ink(),
                    theme::tint_line(),
                );
            }
            if !said.thought.trim().is_empty() {
                let head = Face::Medium.text("Thoughts", 11.0, theme::gray());
                egui::CollapsingHeader::new(head).id_salt("thoughts").show(ui, |ui| {
                    ui.add(words(&said.thought, 11.0, theme::gray()));
                });
            }
            if !said.tools.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    for t in &said.tools {
                        let (sign, ink) = match t.ok {
                            Some(true) => ("\u{2713}", theme::ok()),
                            Some(false) => ("\u{2715}", theme::error()),
                            None => ("...", theme::gray()),
                        };
                        let text = format!("{sign} {}", t.name);
                        let r = theme::pill(
                            ui,
                            text,
                            Face::Mono.size(10.5),
                            ink,
                            theme::raised(),
                            theme::line(),
                            8,
                        );
                        if !t.summary.is_empty() {
                            r.on_hover_text(&t.summary);
                        }
                    }
                });
            }
            // What went wrong is not left to be found under the mouse.
            for t in said.tools.iter().filter(|t| t.ok == Some(false) && !t.summary.is_empty()) {
                ui.add(words(format!("{}: {}", t.name, t.summary), 11.0, theme::error()));
            }
            if let Some(c) = prose::show(ui, &said.text) {
                wish = Some(Wish::Cite(c));
            }
            if let Some(doing) = doing {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0).color(theme::primary()));
                    ui.label(Face::Medium.text(doing, 11.0, theme::ink2()));
                });
            }
            if !said.note.is_empty() {
                ui.add(words(tidy(&said.note), 11.5, theme::warning()));
            }
            ui.horizontal_wrapped(|ui| {
                if said.held.is_some() && button(ui, "Put It In Anyway", Look::plain()).clicked() {
                    wish = Some(Wish::TakeHeld(at));
                }
                if said.drew.is_some() {
                    if button(ui, "View on Draw Canvas \u{2192}", Look::plain()).clicked() {
                        wish = Some(Wish::Draw);
                    }
                    if undo && button(ui, "Undo AI Edit", Look::plain()).clicked() {
                        wish = Some(Wish::Undo);
                    }
                }
            });
            if !said.from.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(small(&said.from));
                    if button(ui, "Copy", Look::link()).on_hover_text("Copy this answer").clicked() {
                        ui.ctx().copy_text(said.text.clone());
                    }
                });
            }
        }),
    }
    wish
}
