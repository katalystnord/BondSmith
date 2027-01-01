//! The frame of a large window in front of the others: a heading, a part that scrolls, and buttons
//! at the bottom.

use egui::{Align, Context, Layout, Margin, Sense, Stroke, Ui, vec2};

use crate::app::BondSmith;
use crate::theme::{self, Face, Look, button};

#[derive(Debug, Clone, Copy)]
pub struct Sheet<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub badge: &'a str,
    pub about: &'a str,
    pub wide: f32,
}

impl Sheet<'_> {
    /// Show it. Gives whether it stays open.
    pub fn show(
        &self,
        app: &mut BondSmith,
        ctx: &Context,
        body: impl FnOnce(&mut BondSmith, &mut Ui),
        foot: impl FnOnce(&mut BondSmith, &mut Ui),
    ) -> bool {
        let mut open = true;
        let all = ctx.content_rect().size();
        let wide = self.wide.min(all.x - 40.0);
        let frame = egui::Frame::window(&ctx.global_style()).inner_margin(0.0).fill(theme::raised());
        let modal = egui::Modal::new(egui::Id::new(self.id)).frame(frame).show(ctx, |ui| {
            ui.set_width(wide);
            ui.spacing_mut().item_spacing.y = 0.0;
            let bar = |ui: &mut Ui, inside: &mut dyn FnMut(&mut Ui)| {
                let frame = egui::Frame::new().fill(theme::chrome()).inner_margin(Margin::symmetric(18, 11));
                frame.corner_radius(8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    inside(ui);
                });
            };
            bar(ui, &mut |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            ui.label(Face::Bold.text(self.title, 14.0, theme::text()));
                            theme::badge(
                                ui,
                                self.badge,
                                Face::MonoBold.size(10.0),
                                theme::primary_ink(),
                                theme::tint_line(),
                            );
                        });
                        ui.label(Face::Regular.text(self.about, 11.0, theme::gray()));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "\u{d7}", Look::option()).on_hover_text("Close (Esc)").clicked() {
                            open = false;
                        }
                    });
                });
            });
            line(ui);
            let scroll = egui::ScrollArea::vertical().max_height((all.y - 190.0).max(160.0));
            let scroll = scroll.min_scrolled_height((all.y - 190.0).max(160.0));
            scroll.auto_shrink([false, true]).show(ui, |ui| {
                egui::Frame::new().inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 6.0;
                    body(app, ui);
                });
            });
            line(ui);
            let mut foot = Some(foot);
            bar(ui, &mut |ui| {
                ui.horizontal(|ui| {
                    if button(ui, "Close", Look::plain()).clicked() {
                        open = false;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(foot) = foot.take() {
                            foot(app, ui);
                        }
                    });
                });
            });
        });
        open && !modal.should_close()
    }
}

fn line(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, theme::line()));
}
