use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::Input;

use super::{MellusApp, is_setup_error};
use crate::kernel::{EnvKind, PythonEnv, resolve_new_venv_target};
use crate::theme::Palette;

impl MellusApp {
    pub(super) fn render_environments_screen(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = self.palette();

        div()
            .id("environments-screen")
            .size_full()
            .bg(p.bg)
            .flex()
            .flex_col()
            .child(self.render_subview_header("Environments & Packages", true, p, cx))
            .child(
                div()
                    .id("environments-scroll")
                    .flex_1()
                    .w_full()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px(px(28.))
                    .py(px(24.))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(1020.))
                            .mx_auto()
                            .flex()
                            .flex_col()
                            .gap(px(16.))
                            .when_some(self.env_setup_status.clone(), |el, msg| {
                                el.child(self.render_setup_banner(msg, p, cx))
                            })
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .gap(px(24.))
                                    .child(
                                        div()
                                            .w(px(400.))
                                            .flex()
                                            .flex_col()
                                            .gap(px(20.))
                                            .child(self.render_envs_section(p, cx))
                                            .child(self.render_create_env_section(p, cx)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .child(self.render_packages_section(p, cx)),
                                    ),
                            ),
                    ),
            )
    }

    pub(super) fn render_subview_header(
        &self,
        title: &'static str,
        show_refresh: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .w_full()
            .h(px(46.))
            .px(px(20.))
            .bg(p.surface)
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(
                        div()
                            .id("subview-back")
                            .px(px(9.))
                            .py(px(4.))
                            .rounded(px(6.))
                            .text_xs()
                            .cursor_pointer()
                            .bg(p.surface_elevated)
                            .text_color(p.text)
                            .border_1()
                            .border_color(p.border)
                            .hover(move |s| s.border_color(p.border_active))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go_back(cx);
                            }))
                            .child("← Back"),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(title),
                    ),
            )
            .when(show_refresh, |el| {
                el.child(
                    div()
                        .id("subview-refresh-envs")
                        .px(px(10.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .text_xs()
                        .cursor_pointer()
                        .bg(p.surface_elevated)
                        .text_color(p.text_muted)
                        .border_1()
                        .border_color(p.border)
                        .hover(move |s| s.border_color(p.border_active).text_color(p.text))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_envs(cx);
                            this.refresh_active_packages(cx);
                        }))
                        .child("↻ Refresh"),
                )
            })
    }

    fn render_create_env_section(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let primary_fg = if p.is_dark { p.bg } else { p.cell_bg };
        let label = if self.has_uv {
            "+ Create Env (uv)"
        } else {
            "+ Create Env (venv)"
        };
        let typed_name = self.new_env_name.read(cx).value().to_string();
        let (target_dir, _, _) =
            resolve_new_venv_target(&typed_name, &self.env_target_parent_dir());
        let path_preview = format!("Path: {}", target_dir.display());
        let has_custom_folder = self.custom_env_parent.is_some();

        div()
            .p(px(14.))
            .rounded(px(10.))
            .bg(p.cell_bg)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.render_new_env_header(has_custom_folder, p, cx))
            .child(Input::new(&self.new_env_name))
            .child(self.render_template_selector(p, cx))
            .child(
                div()
                    .text_xs()
                    .text_color(p.text_dim)
                    .overflow_hidden()
                    .child(path_preview),
            )
            .child(
                div()
                    .id("btn-create-venv")
                    .w_full()
                    .px(px(12.))
                    .py(px(8.))
                    .rounded(px(8.))
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .when(self.env_busy, |el| el.opacity(0.5))
                    .when(!self.env_busy, |el| {
                        el.cursor_pointer().hover(move |s| s.bg(p.accent_secondary))
                    })
                    .bg(p.accent)
                    .text_color(primary_fg)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.create_env_from_panel(window, cx);
                    }))
                    .child(if self.env_busy { "Working…" } else { label }),
            )
    }

    fn render_new_env_header(
        &self,
        has_custom_folder: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("NEW ENVIRONMENT"),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        div()
                            .id("btn-pick-env-folder")
                            .px(px(8.))
                            .py(px(2.))
                            .rounded(px(5.))
                            .text_xs()
                            .cursor_pointer()
                            .bg(p.surface)
                            .text_color(p.text_muted)
                            .border_1()
                            .border_color(p.border)
                            .hover(move |s| s.border_color(p.border_active).text_color(p.text))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_env_folder_dialog(cx);
                            }))
                            .child("Folder…"),
                    )
                    .when(has_custom_folder, |el| {
                        el.child(
                            div()
                                .id("btn-reset-env-folder")
                                .px(px(5.))
                                .py(px(2.))
                                .rounded(px(5.))
                                .text_xs()
                                .cursor_pointer()
                                .text_color(p.text_dim)
                                .hover(move |s| s.bg(p.surface).text_color(p.text))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clear_custom_env_folder(cx);
                                }))
                                .child("×"),
                        )
                    }),
            )
    }

    fn render_envs_section(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let env_cards: Vec<_> = self
            .envs
            .iter()
            .enumerate()
            .map(|(idx, env)| {
                let is_active = self.active_env_id.as_deref() == Some(env.id.as_str());
                self.render_env_card(idx, env, is_active, p, cx)
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child("ENVIRONMENTS"),
            )
            .when(env_cards.is_empty(), |el| {
                el.child(
                    div()
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(p.cell_bg)
                        .border_1()
                        .border_color(p.border)
                        .text_xs()
                        .text_color(p.text_dim)
                        .child("No Python environments yet. Create one below."),
                )
            })
            .children(env_cards)
    }

    fn render_env_card(
        &self,
        idx: usize,
        env: &PythonEnv,
        is_active: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let env_for_select = env.clone();
        let env_for_install = env.clone();
        let env_for_delete = env.clone();
        let subtitle = env
            .python_path
            .as_ref()
            .map(|path| path.to_string_lossy().to_string())
            .or_else(|| env.kernelspec_name.clone())
            .unwrap_or_default();

        div()
            .id(SharedString::from(format!("env-card-{idx}")))
            .w_full()
            .p(px(12.))
            .rounded(px(8.))
            .bg(if is_active {
                p.surface_elevated
            } else {
                p.cell_bg
            })
            .border_1()
            .border_color(if is_active { p.border_active } else { p.border })
            .flex()
            .flex_col()
            .gap(px(6.))
            .when(env.has_ipykernel, |el| {
                el.cursor_pointer()
                    .hover(move |s| s.border_color(p.border_active))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_env(env_for_select.clone(), cx);
                    }))
            })
            .child(self.render_env_card_header(idx, env, env_for_delete, is_active, p, cx))
            .when(!subtitle.is_empty(), |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(p.text_dim)
                        .overflow_hidden()
                        .child(subtitle),
                )
            })
            .when(!env.has_ipykernel && env.python_path.is_some(), |el| {
                el.child(
                    div()
                        .id(SharedString::from(format!("env-install-{idx}")))
                        .mt(px(2.))
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(6.))
                        .text_xs()
                        .cursor_pointer()
                        .bg(p.surface_elevated)
                        .text_color(p.accent)
                        .border_1()
                        .border_color(p.border)
                        .hover(move |s| s.border_color(p.accent))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.install_ipykernel_in_env(env_for_install.clone(), cx);
                        }))
                        .child("Install ipykernel"),
                )
            })
    }

    fn render_env_card_header(
        &self,
        idx: usize,
        env: &PythonEnv,
        env_for_delete: PythonEnv,
        is_active: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (status_color, status_text, active_pill) = if is_active && env.has_ipykernel {
            (p.success, "● Active", true)
        } else if env.has_ipykernel {
            (p.text_dim, "Ready", false)
        } else {
            (p.warning, "No ipykernel", false)
        };
        let kind_color = match env.kind {
            EnvKind::LocalVenv => p.accent_secondary,
            EnvKind::GlobalVenv => p.accent,
            _ => p.text_dim,
        };
        let deletable = env.is_deletable();

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child(env.name.clone()),
                    )
                    .child(
                        div()
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .bg(p.surface)
                            .text_xs()
                            .text_color(kind_color)
                            .child(env.kind.label()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .when(active_pill, |el| {
                                el.px(px(7.))
                                    .py(px(1.))
                                    .rounded(px(5.))
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.success)
                            })
                            .text_xs()
                            .font_weight(if active_pill {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(status_color)
                            .child(status_text),
                    )
                    .when(deletable && !self.env_busy, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("env-delete-{idx}")))
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .text_xs()
                                .cursor_pointer()
                                .text_color(p.text_dim)
                                .hover(move |s| s.bg(p.surface).text_color(p.error))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.delete_env(env_for_delete.clone(), cx);
                                }))
                                .child("×"),
                        )
                    }),
            )
    }
    fn render_setup_banner(
        &self,
        msg: String,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_err = !self.env_busy && is_setup_error(&msg);
        let busy = self.env_busy;

        div()
            .w_full()
            .px(px(12.))
            .py(px(9.))
            .rounded(px(8.))
            .bg(p.cell_bg)
            .border_1()
            .border_color(if is_err { p.error } else { p.accent })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(busy, |el| el.child(render_loading_dots(self.busy_tick, p)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(if is_err { p.error } else { p.text })
                            .child(msg),
                    ),
            )
            .when(!busy, |el| {
                el.child(
                    div()
                        .id("setup-banner-dismiss")
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .text_xs()
                        .cursor_pointer()
                        .text_color(p.text_dim)
                        .hover(move |s| s.bg(p.surface_elevated).text_color(p.text))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.env_setup_status = None;
                            cx.notify();
                        }))
                        .child("×"),
                )
            })
    }
}

fn render_loading_dots(tick: u8, p: Palette) -> impl IntoElement {
    let active = (tick % 3) as usize;
    let dots: Vec<_> = (0..3)
        .map(|i| {
            div().w(px(6.)).h(px(6.)).rounded_full().bg(if i == active {
                p.accent
            } else {
                p.border
            })
        })
        .collect();
    div().flex().items_center().gap(px(4.)).children(dots)
}
