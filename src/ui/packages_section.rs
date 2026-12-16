use std::path::PathBuf;

use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::input::Input;

use super::MellusApp;
use crate::kernel::{
    ALL_TEMPLATES, CatalogPackage, InstalledPackage, parse_package_specs, suggest_packages,
};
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
        let raw = self.new_pkg_input.read(cx).value().to_string();
        let specs = parse_package_specs(&raw);
        if specs.is_empty() {
            return;
        }
        self.install_named_packages(specs, window, cx);
    }

    pub(super) fn install_named_packages(
        &mut self,
        specs: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.env_busy {
            return;
        }
        let Some(py) = self.active_python_path() else {
            return;
        };
        if specs.is_empty() {
            return;
        }
        self.env_busy = true;
        self.env_setup_status = Some(format!("Installing {}…", specs.join(", ")));
        self.kernel.install_packages(py, specs);
        self.new_pkg_input.update(cx, |input, cx| {
            input.set_value("", window, cx);
        });
        cx.notify();
    }

    pub(super) fn uninstall_package_from_active(&mut self, name: String, cx: &mut Context<Self>) {
        if self.env_busy {
            return;
        }
        if let Some(py) = self.active_python_path() {
            self.env_busy = true;
            self.env_setup_status = Some(format!("Removing {name}…"));
            self.kernel.uninstall_package(py, name);
            cx.notify();
        }
    }

    fn find_installed_version(&self, name: &str) -> Option<&str> {
        self.installed_packages
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
            .map(|p| p.version.as_str())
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
        let typed = self.new_pkg_input.read(cx).value().to_string();
        let suggestions = suggest_packages(&typed, 5);

        div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(self.render_packages_header(has_python, p, cx))
            .when(!has_python, |el| {
                el.child(
                    div()
                        .p(px(14.))
                        .rounded(px(8.))
                        .bg(p.cell_bg)
                        .border_1()
                        .border_color(p.border)
                        .text_xs()
                        .text_color(p.text_dim)
                        .child("Select or create a Python environment to inspect and install packages."),
                )
            })
            .when(has_python, |el| {
                el.child(self.render_install_pkg_bar(p, cx))
                    .when(!suggestions.is_empty(), |el| {
                        el.child(self.render_suggestions_box(&suggestions, p, cx))
                    })
                    .child(self.render_packages_list(p, cx))
            })
    }

    fn render_packages_header(
        &self,
        has_python: bool,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let active_name = self
            .active_env_id
            .as_deref()
            .and_then(|id| self.envs.iter().find(|e| e.id == id))
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let total_count = self.installed_packages.len();
        let installed_count = self
            .installed_packages
            .iter()
            .filter(|pkg| pkg.top_level)
            .count();
        let heading = if active_name.is_empty() {
            "PACKAGES".to_string()
        } else {
            format!("PACKAGES IN {active_name}")
        };
        let show_all = self.show_all_packages;

        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child(heading),
            )
            .when(has_python && total_count > 0, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(pkg_tab_pill(
                            "pkg-tab-main",
                            format!("Installed ({installed_count})"),
                            !show_all,
                            p,
                            cx.listener(|this, _, _, cx| {
                                this.show_all_packages = false;
                                cx.notify();
                            }),
                        ))
                        .child(pkg_tab_pill(
                            "pkg-tab-all",
                            format!("All deps ({total_count})"),
                            show_all,
                            p,
                            cx.listener(|this, _, _, cx| {
                                this.show_all_packages = true;
                                cx.notify();
                            }),
                        )),
                )
            })
    }

    fn render_packages_list(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let rows: Vec<_> = self
            .installed_packages
            .iter()
            .filter(|pkg| self.show_all_packages || pkg.top_level)
            .enumerate()
            .map(|(idx, pkg)| self.render_package_row(idx, pkg, p, cx).into_any_element())
            .collect();

        div()
            .id("packages-list")
            .w_full()
            .max_h(px(480.))
            .overflow_y_scroll()
            .rounded(px(8.))
            .bg(p.cell_bg)
            .border_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .when(rows.is_empty(), |list| {
                list.p(px(12.)).child(
                    div()
                        .text_xs()
                        .text_color(p.text_dim)
                        .child("Loading installed packages…"),
                )
            })
            .children(rows)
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
            .gap(px(8.))
            .child(div().flex_1().child(Input::new(&self.new_pkg_input)))
            .child(
                div()
                    .id("btn-install-pkg")
                    .px(px(12.))
                    .py(px(7.))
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

    fn render_suggestions_box(
        &self,
        suggestions: &[&'static CatalogPackage],
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let rows: Vec<_> = suggestions
            .iter()
            .enumerate()
            .map(|(idx, pkg)| {
                self.render_suggestion_row(idx, pkg, p, cx)
                    .into_any_element()
            })
            .collect();

        div()
            .w_full()
            .rounded(px(8.))
            .bg(p.surface)
            .border_1()
            .border_color(p.border_active)
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(12.))
                    .py(px(5.))
                    .border_b_1()
                    .border_color(p.border)
                    .text_xs()
                    .text_color(p.text_dim)
                    .child("Suggestions"),
            )
            .children(rows)
    }

    fn render_suggestion_row(
        &self,
        idx: usize,
        pkg: &'static CatalogPackage,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let installed_ver = self
            .find_installed_version(pkg.name)
            .map(ToString::to_string);
        let name_install = pkg.name.to_string();
        let name_remove = pkg.name.to_string();

        div()
            .id(SharedString::from(format!("pkg-sug-{idx}")))
            .w_full()
            .px(px(12.))
            .py(px(7.))
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .overflow_hidden()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(p.text)
                            .child(pkg.name),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(p.text_dim)
                            .overflow_hidden()
                            .child(pkg.summary),
                    ),
            )
            .child(match installed_ver {
                Some(ver) => div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(crate::theme::mono_font())
                            .text_xs()
                            .text_color(p.text_muted)
                            .child(ver),
                    )
                    .child(installed_badge(p))
                    .child(
                        div()
                            .id(SharedString::from(format!("pkg-sug-rm-{idx}")))
                            .px(px(5.))
                            .py(px(1.))
                            .rounded(px(4.))
                            .text_xs()
                            .cursor_pointer()
                            .text_color(p.text_dim)
                            .hover(move |s| s.bg(p.surface_elevated).text_color(p.error))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.uninstall_package_from_active(name_remove.clone(), cx);
                            }))
                            .child("×"),
                    )
                    .into_any_element(),
                None => div()
                    .id(SharedString::from(format!("pkg-sug-add-{idx}")))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .cursor_pointer()
                    .bg(p.surface_elevated)
                    .text_color(p.accent)
                    .border_1()
                    .border_color(p.border)
                    .hover(move |s| s.border_color(p.accent))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.install_named_packages(vec![name_install.clone()], window, cx);
                    }))
                    .child("+ Install")
                    .into_any_element(),
            })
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
            .px(px(12.))
            .py(px(7.))
            .border_b_1()
            .border_color(p.border)
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(p.text)
                    .overflow_hidden()
                    .child(pkg.name.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .font_family(crate::theme::mono_font())
                            .text_xs()
                            .text_color(p.text_muted)
                            .child(pkg.version.clone()),
                    )
                    .child(if pkg.top_level {
                        installed_badge(p).into_any_element()
                    } else {
                        dependency_badge(p).into_any_element()
                    })
                    .when(is_core, |el| {
                        el.child(
                            div()
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(4.))
                                .bg(p.surface)
                                .text_xs()
                                .text_color(p.accent_secondary)
                                .child("core"),
                        )
                    })
                    .when(!is_core && !self.env_busy, |el| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("pkg-rm-{idx}")))
                                .px(px(5.))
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

fn pkg_tab_pill(
    id: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    p: Palette,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .px(px(8.))
        .py(px(2.))
        .rounded(px(5.))
        .text_xs()
        .cursor_pointer()
        .bg(if active {
            p.surface_elevated
        } else {
            p.surface
        })
        .text_color(if active { p.accent } else { p.text_dim })
        .border_1()
        .border_color(if active { p.border_active } else { p.border })
        .on_click(on_click)
        .child(label.into())
}

fn installed_badge(p: Palette) -> impl IntoElement {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(p.surface)
        .text_xs()
        .text_color(p.success)
        .child("Installed")
}

fn dependency_badge(p: Palette) -> impl IntoElement {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .bg(p.surface)
        .text_xs()
        .text_color(p.text_dim)
        .child("Dependency")
}
