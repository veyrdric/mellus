use std::path::PathBuf;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::Input;

use super::MellusApp;
use crate::kernel::{ALL_TEMPLATES, InstalledPackage, parse_package_specs};
use crate::theme::Palette;

impl MellusApp {
    pub(super) fn active_python_path(&self) -> Option<PathBuf> {
        let active_id = self.active_env_id.as_deref()?;
        self.envs
            .iter()
            .find(|e| e.id == active_id)
            .and_then(|e| e.python_path.clone())
    }

    pub(super) fn refresh_active_packages(&mut self, cx: &mut Context<Self>) {
        if let Some(py) = self.active_python_path() {
            self.kernel.list_packages(py);
            cx.notify();
        }
    }

    pub(super) fn install_packages_from_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(py) = self.active_python_path() else {
            return;
        };
        let raw = self.new_pkg_input.read(cx).value().to_string();
        let specs = parse_package_specs(&raw);
        if specs.is_empty() {
            return;
        }
        self.kernel.install_packages(py, specs);
        self.new_pkg_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        cx.notify();
    }

    pub(super) fn uninstall_package_from_active(&mut self, name: String, cx: &mut Context<Self>) {
        if let Some(py) = self.active_python_path() {
            self.kernel.uninstall_package(py, name);
            cx.notify();
        }
    }

    pub(super) fn render_template_selector(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let selected = ALL_TEMPLATES
            .get(self.selected_template)
            .unwrap_or(&ALL_TEMPLATES[0]);

        let pills: Vec<_> = ALL_TEMPLATES
            .iter()
            .enumerate()
            .map(|(idx, tpl)| {
                let is_active = idx == self.selected_template;
                div()
                    .id(SharedString::from(format!("tpl-{}", tpl.id)))
                    .px(px(8.))
                    .py(px(4.))
                    .rounded(px(6.))
                    .text_xs()
                    .cursor_pointer()
                    .bg(if is_active {
                        p.surface_elevated
                    } else {
                        p.surface
                    })
                    .text_color(if is_active { p.accent } else { p.text_muted })
                    .border_1()
                    .border_color(if is_active { p.border_active } else { p.border })
                    .hover(move |s| s.border_color(p.border_active))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected_template = idx;
                        cx.notify();
                    }))
                    .child(tpl.name)
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().flex().flex_wrap().gap(px(6.)).children(pills))
            .child(
                div()
                    .text_xs()
                    .text_color(p.text_dim)
                    .child(format!("Includes: {}", selected.description)),
            )
    }

    pub(super) fn render_packages_section(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let has_python = self.active_python_path().is_some();
        let pkg_count = self.installed_packages.len();
        let rows: Vec<_> = self
            .installed_packages
            .iter()
            .enumerate()
            .map(|(idx, pkg)| self.render_package_row(idx, pkg, p, cx).into_any_element())
            .collect();

        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(p.text_muted)
                            .child(format!("PACKAGES ({pkg_count})")),
                    )
                    .when(has_python, |el| {
                        el.child(
                            div()
                                .id("packages-refresh")
                                .px(px(6.))
                                .py(px(2.))
                                .rounded(px(5.))
                                .text_xs()
                                .cursor_pointer()
                                .text_color(p.text_muted)
                                .hover(move |s| s.bg(p.surface_elevated).text_color(p.text))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_active_packages(cx);
                                }))
                                .child("↻"),
                        )
                    }),
            )
            .when(!has_python, |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(p.text_dim)
                        .child("Select or create a Python environment to manage packages."),
                )
            })
            .when(has_python, |el| {
                el.child(self.render_install_pkg_bar(p, cx)).child(
                    div()
                        .id("packages-list")
                        .w_full()
                        .max_h(px(240.))
                        .overflow_y_scroll()
                        .rounded(px(8.))
                        .bg(p.cell_bg)
                        .border_1()
                        .border_color(p.border)
                        .flex()
                        .flex_col()
                        .when(rows.is_empty(), |list| {
                            list.p(px(10.)).child(
                                div()
                                    .text_xs()
                                    .text_color(p.text_dim)
                                    .child("Loading installed packages…"),
                            )
                        })
                        .children(rows),
                )
            })
    }

    fn render_install_pkg_bar(
        &self,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let primary_fg = if p.is_dark { p.bg } else { p.cell_bg };
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(div().flex_1().child(Input::new(&self.new_pkg_input)))
            .child(
                div()
                    .id("btn-install-pkg")
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .cursor_pointer()
                    .bg(p.accent)
                    .text_color(primary_fg)
                    .hover(move |s| s.bg(p.accent_secondary))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.install_packages_from_input(window, cx);
                    }))
                    .child("+ Install"),
            )
    }

    fn render_package_row(
        &self,
        idx: usize,
        pkg: &InstalledPackage,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let is_core = pkg.name.eq_ignore_ascii_case("ipykernel");
        let name_for_remove = pkg.name.clone();

        div()
            .id(SharedString::from(format!("pkg-row-{idx}")))
            .w_full()
            .px(px(10.))
            .py(px(6.))
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(
                div()
                    .text_xs()
                    .text_color(p.text)
                    .overflow_hidden()
                    .child(pkg.name.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_dim)
                            .child(pkg.version.clone()),
                    )
                    .when(is_core, |el| {
                        el.child(
                            div()
                                .px(px(4.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(p.surface)
                                .text_xs()
                                .text_color(p.accent_secondary)
                                .child("core"),
                        )
                    })
                    .when(!is_core, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("pkg-rm-{idx}")))
                                .px(px(4.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .text_xs()
                                .cursor_pointer()
                                .text_color(p.text_dim)
                                .hover(move |s| s.bg(p.surface_elevated).text_color(p.error))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.uninstall_package_from_active(name_for_remove.clone(), cx);
                                }))
                                .child("×"),
                        )
                    }),
            )
    }
}
