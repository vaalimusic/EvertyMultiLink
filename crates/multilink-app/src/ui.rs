use super::*;

const BG: Color = Color::rgba(11, 15, 21, 255);
const SIDE: Color = Color::rgba(15, 20, 28, 255);
const PANEL: Color = Color::rgba(21, 28, 37, 255);
const LINE: Color = Color::rgba(40, 51, 65, 255);
const TEXT: Color = Color::rgba(239, 244, 250, 255);
const MUTED: Color = Color::rgba(146, 160, 179, 255);
const ACCENT: Color = Color::rgba(107, 225, 184, 255);
const SOFT: Color = Color::rgba(24, 48, 42, 255);
const DANGER: Color = Color::rgba(240, 80, 80, 255);
const WARNING: Color = Color::rgba(240, 180, 0, 255);

#[derive(Default)]
pub(super) struct TextCache(std::collections::HashMap<(String, u64, bool), Arc<TextLayout>>);

#[derive(Default)]
pub(super) struct InputView {
    value: String,
    layout: Option<Arc<TextLayout>>,
    start: usize,
    plain: bool,
}
impl InputView {
    pub fn search() -> Self {
        Self {
            plain: true,
            ..Self::default()
        }
    }
    pub fn index_at(&self, x: f64) -> usize {
        self.start
            + self
                .layout
                .as_ref()
                .map(|l| l.index_at_x(x, self.value.len()))
                .unwrap_or(0)
    }
    fn paint(
        &mut self,
        edit: &TextEdit,
        scroll: &mut f64,
        rect: LogicalRect,
        focused: bool,
        caret_on: bool,
        hovered: bool,
        placeholder: &str,
        c: &mut Canvas<'_>,
    ) {
        // Shape only a small UTF-8 window, even when pasting a multi-MB payload.
        let raw = edit.text();
        let mut start = edit.caret().saturating_sub(768);
        while !raw.is_char_boundary(start) {
            start += 1;
        }
        let mut end = (edit.caret() + 768).min(raw.len());
        while !raw.is_char_boundary(end) {
            end -= 1;
        }
        let value = raw[start..end].replace(['\n', '\r', '\t'], " ");
        if self.layout.is_none() || self.value != value {
            self.layout = Some(Arc::new(c.text.shape(
                &value,
                &TextStyle {
                    font_size: LogicalPx(14.0),
                    line_height: LogicalPx(20.0),
                    ..TextStyle::default()
                },
                None,
            )));
            self.value = value;
        }
        self.start = start;
        let layout = self.layout.as_ref().unwrap().clone();
        let caret = layout.caret_x(edit.caret() - start);
        let inner = rect.size.width.0 - 28.0;
        *scroll = (*scroll).clamp((caret - inner + 2.0).max(0.0), caret.max(0.0));
        *scroll = (*scroll).min((layout.metrics.size.width.0 - inner + 4.0).max(0.0));
        if !self.plain {
            c.b.fill_rect(rect, BG, 8.0);
            c.b.stroke_rect(
                rect,
                if focused {
                    ACCENT
                } else if hovered {
                    MUTED
                } else {
                    LINE
                },
                if focused { 1.5 } else { 1.0 },
                8.0,
            );
        }
        c.b.push_clip(rect.inset(Insets::all(2.0)));
        let left = rect.left() + 14.0;
        let top = rect.top() + (rect.size.height.0 - 20.0) / 2.0;
        if raw.is_empty() {
            c.text(left, top, placeholder, 14.0, MUTED, false);
        } else {
            if let Some((a, b)) = edit.selection() {
                let a = a.clamp(start, end) - start;
                let b = b.clamp(start, end) - start;
                let xa = layout.caret_x(a);
                let xb = layout.caret_x(b);
                c.rect(
                    left + xa - *scroll,
                    top,
                    (xb - xa).max(0.0),
                    20.0,
                    SOFT,
                    2.0,
                );
            }
            c.b.text(LogicalPoint::new(left - *scroll, top), layout, TEXT);
        }
        if focused && caret_on {
            c.rect(left + caret - *scroll, top + 1.0, 1.5, 18.0, ACCENT, 0.0);
        }
        let _ = c.b.pop_clip();
    }
}

struct Canvas<'a> {
    language: i18n::Language,
    tooltip: Option<(LogicalRect, String)>,
    b: PaintBuilder,
    text: &'a mut TextSystem,
    cache: &'a mut TextCache,
    hover: Option<Action>,
    pressed: Option<Action>,
    locked: bool,
    busy: bool,
    hits: Vec<(LogicalRect, Action)>,
    disabled_hits: Vec<(LogicalRect, String)>,
}
impl Canvas<'_> {
    fn disabled_reason(&self, action: Action) -> String {
        if self.busy {
            return "Подождите…".into();
        }
        match action {
            Action::ToggleSystemProxy | Action::ToggleTun | Action::ToggleIsolateLocalProxy => {
                "Отключите VPN для смены сетевого режима".into()
            }
            Action::Policy => "Отключите VPN для смены алгоритма выбора".into(),
            Action::ClearServers => "Отключите VPN для очистки списка серверов".into(),
            Action::Import => "Отключите VPN для добавления новых серверов".into(),
            Action::EditSubscriptionUrl(_)
            | Action::RenameSubscription(_)
            | Action::DeleteSubscription(_) => "Отключите VPN для изменения подписки".into(),
            Action::DisableAllServers => "Нельзя выключить все серверы при активном VPN".into(),
            _ => "Недоступно при активном VPN. Отключите VPN для изменения.".into(),
        }
    }
    fn icon_button(&mut self, x: f64, y: f64, icon: u32, action: Action, hint: &str) {
        self.button(x, y, 40.0, "", action, false);
        self.b.icon(
            IconId(icon),
            LogicalRect::from_xywh(x + 10.0, y + 10.0, 20.0, 20.0),
            if self.busy { MUTED } else { TEXT },
        );
        if self.hover == Some(action) {
            self.tooltip = Some((LogicalRect::from_xywh(x, y, 40.0, 40.0), hint.into()));
        }
    }
    fn icon_label_button(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        icon: u32,
        label: &str,
        action: Action,
        primary: bool,
    ) {
        self.button(x, y, width, "", action, primary);
        let enabled = self.hits.last().is_some_and(|(_, a)| *a == action);
        let color = if !enabled {
            MUTED
        } else if primary {
            BG
        } else {
            TEXT
        };
        self.b.icon(
            IconId(icon),
            LogicalRect::from_xywh(x + 14.0, y + 11.0, 18.0, 18.0),
            color,
        );
        self.fitted_text(x + 42.0, y + 10.0, width - 54.0, label, 13.0, color, true);
    }
    fn toggle(&mut self, x: f64, y: f64, on: bool, action: Action) {
        self.button(x, y, 54.0, "", action, false);
        let enabled = match action {
            Action::ToggleAutostart
            | Action::ToggleAutoconnect
            | Action::ToggleRulesOnly
            | Action::ToggleIsolateLocalProxy => true,
            Action::Toggle(_) => !self.busy,
            _ => !self.locked,
        };
        self.rect(
            x + 5.0,
            y + 7.0,
            44.0,
            24.0,
            if on {
                if enabled {
                    ACCENT
                } else {
                    ACCENT.mix(PANEL, 0.5)
                }
            } else {
                LINE
            },
            12.0,
        );
        self.rect(
            x + if on { 28.0 } else { 8.0 },
            y + 10.0,
            18.0,
            18.0,
            if on { BG } else { MUTED },
            9.0,
        );
    }
    fn paint_tooltip(&mut self, w: f64, h: f64) {
        if let Some((anchor, label)) = self.tooltip.take() {
            let label = i18n::tr(self.language, &label);
            let width = (label.chars().count() as f64 * 6.6 + 24.0).clamp(120.0, 420.0);
            let x = anchor.left().min(w - width - 12.0).max(12.0);
            let y = if anchor.bottom() + 48.0 > h {
                anchor.top() - 42.0
            } else {
                anchor.bottom() + 7.0
            };
            self.b.set_layer(PaintLayer::Tooltip);
            self.card(x, y, width, 34.0);
            self.text(x + 12.0, y + 7.0, &label, 12.0, TEXT, false);
        }
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: Color, radius: f64) {
        self.b.fill_rect(
            LogicalRect::from_xywh(x, y, w.max(0.0), h.max(0.0)),
            color,
            radius,
        );
    }
    fn line(&mut self, x: f64, y: f64, w: f64) {
        self.rect(x, y, w, 1.0, LINE, 0.0);
    }
    fn card(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let rect = LogicalRect::from_xywh(x, y, w, h);
        self.b.fill_rect(
            LogicalRect::from_xywh(x, y + 3.0, w, h),
            Color::rgba(0, 0, 0, 24),
            16.0,
        );
        self.b.fill_rect(rect, PANEL, 16.0);
        self.b.stroke_rect(rect, LINE.with_opacity(0.8), 1.0, 16.0);
    }
    fn text(&mut self, x: f64, y: f64, value: &str, size: f64, color: Color, bold: bool) {
        let translated = i18n::tr(self.language, value);
        let value = translated.as_ref();
        self.raw_text(x, y, value, size, color, bold);
    }
    fn raw_text(&mut self, x: f64, y: f64, value: &str, size: f64, color: Color, bold: bool) {
        let style = TextStyle {
            family: FontFamily::Named(
                if cfg!(target_os = "macos") {
                    "Helvetica Neue"
                } else if cfg!(target_os = "linux") {
                    "DejaVu Sans"
                } else {
                    "Segoe UI"
                }
                .into(),
            ),
            weight: if bold {
                FontWeight::Semibold
            } else {
                FontWeight::Regular
            },
            font_size: LogicalPx(size),
            line_height: LogicalPx(size * 1.4),
            ..TextStyle::default()
        };
        let key = (value.to_owned(), size.to_bits(), bold);
        let layout = if let Some(layout) = self.cache.0.get(&key) {
            layout.clone()
        } else {
            let layout = Arc::new(self.text.shape(value, &style, None));
            if self.cache.0.len() >= 512 {
                self.cache.0.clear();
            }
            self.cache.0.insert(key, layout.clone());
            layout
        };
        self.b.text(LogicalPoint::new(x, y), layout, color);
    }
    fn centered_text(&mut self, cx: f64, cy: f64, value: &str, size: f64, color: Color) {
        let translated = i18n::tr(self.language, value);
        let value = translated.as_ref();
        let style = TextStyle {
            family: FontFamily::Named(
                if cfg!(target_os = "macos") {
                    "Helvetica Neue"
                } else if cfg!(target_os = "linux") {
                    "DejaVu Sans"
                } else {
                    "Segoe UI"
                }
                .into(),
            ),
            weight: FontWeight::Regular,
            font_size: LogicalPx(size),
            line_height: LogicalPx(size * 1.4),
            ..TextStyle::default()
        };
        let metrics = self.text.shape(value, &style, None).metrics;
        self.text(
            cx - metrics.size.width.0 / 2.0,
            cy - metrics.size.height.0 / 2.0,
            value,
            size,
            color,
            false,
        );
    }
    fn fitted_text(
        &mut self,
        x: f64,
        y: f64,
        width: f64,
        label: &str,
        size: f64,
        color: Color,
        bold: bool,
    ) {
        let translated = i18n::tr(self.language, label).into_owned();
        let limit = width.max(0.0);
        let value = if self.text_width(&translated, size, bold) <= limit {
            translated
        } else {
            let boundaries: Vec<_> = translated
                .char_indices()
                .map(|(i, _)| i)
                .chain(std::iter::once(translated.len()))
                .collect();
            let (mut low, mut high) = (0, boundaries.len() - 1);
            while low < high {
                let mid = (low + high + 1) / 2;
                if self.text_width(&format!("{}…", &translated[..boundaries[mid]]), size, bold)
                    <= limit
                {
                    low = mid;
                } else {
                    high = mid - 1;
                }
            }
            format!("{}…", &translated[..boundaries[low]])
        };
        self.b
            .push_clip(LogicalRect::from_xywh(x, y, width.max(0.0), size * 1.5));
        self.raw_text(x, y, &value, size, color, bold);
        let _ = self.b.pop_clip();
    }
    fn button(&mut self, x: f64, y: f64, w: f64, label: &str, action: Action, primary: bool) {
        let r = LogicalRect::from_xywh(x, y, w, 40.0);
        let enabled = match action {
            Action::FocusSearch | Action::ClearSearch => true,
            Action::Nav(_)
            | Action::Language
            | Action::SelectLanguage(_)
            | Action::HelpSection(_) => true,
            Action::OpenAboutSite
            | Action::OpenGitHub
            | Action::OpenDonate
            | Action::CopyProxy => true,
            Action::ShareNode(_) | Action::ShareSubscription(_) => true,
            Action::OpenLanSync | Action::CopyQrContent => !self.busy,
            Action::ToggleLanGateway => !self.locked,
            Action::ImportNodeFile => !self.locked,
            Action::ShareLanGateway | Action::CopyLanGatewayKey => !self.busy,
            Action::RankServers => true,
            Action::Compact
            | Action::Expanded
            | Action::ToggleAutostart
            | Action::ToggleAutoconnect
            | Action::ToggleRulesOnly
            | Action::OpenSetPin
            | Action::RemovePin
            | Action::LockPin
            | Action::CheckUpdate
            | Action::OpenUpdateLink
            | Action::ShowAntigravityPatches(_)
            | Action::CloseServerDiagnostics
            | Action::CloseAntigravityServersCheck
            | Action::ShowProxyIsolationDetails => true,
            Action::Connect
            | Action::Close
            | Action::Paste
            | Action::ChooseApplication
            | Action::ManualProcess
            | Action::Submit => !self.busy,
            Action::SelectRuleTarget(_) | Action::TargetPage(_) => !self.busy,
            Action::RefreshSubscription(_) => !self.busy,
            Action::ExportSettings | Action::ImportSettings => !self.busy,
            Action::Toggle(_) | Action::EnableAllServers | Action::DisableAllServers => !self.busy,
            Action::AddRule
            | Action::AddRuDomains
            | Action::AddProcessRule
            | Action::AddAntigravity
            | Action::AddYoutube
            | Action::ToggleRuleFailover
            | Action::RuleField(_)
            | Action::RuleDetails(_)
            | Action::ToggleRule(_)
            | Action::DeleteRule(_)
            | Action::EditRule(_)
            | Action::RuleNote
            | Action::ImportRoutes
            | Action::ExportRoutes
            | Action::ReplaceRoutes
            | Action::Policy
            | Action::RuleTarget
            | Action::ScanAntigravityPatches
            | Action::TogglePatchComponent(_)
            | Action::ToggleMacPatchLibraries
            | Action::ApplyAntigravityPatches
            | Action::RestoreAntigravityPatches
            | Action::ToggleAntigravityAutoSelect
            | Action::OpenServerDiagnostics(_)
            | Action::RunServerDiagnostics(_)
            | Action::SetDiagnosticsPreset(_)
            | Action::OpenAntigravityServersCheck
            | Action::RunAntigravityServersCheck
            | Action::PingServer(_)
            | Action::OpenServerChain(_)
            | Action::CloseServerChain(_)
            | Action::SetServerRelay(_, _)
            | Action::ChainPage(_)
            | Action::CycleServerRelay(_)
            | Action::ClearServerRelay(_)
            | Action::CheckSingleAntigravityServer(_)
            | Action::SelectAntigravityServer(_)
            | Action::AntigravityCheckPage(_) => !self.busy,
            _ => !self.locked,
        };
        let hovered = enabled && self.hover == Some(action);
        let pressed = hovered && self.pressed == Some(action);
        let selection = matches!(
            action,
            Action::ShowAntigravityPatches(_)
                | Action::SelectLanguage(_)
                | Action::TogglePatchComponent(_)
        );
        let base = if primary {
            if selection {
                SOFT
            } else {
                ACCENT
            }
        } else {
            Color::rgba(29, 39, 51, 255)
        };
        let color = if !enabled {
            base.mix(PANEL, 0.65)
        } else if pressed {
            base.mix(BG, 0.22)
        } else if hovered {
            base.mix(Color::rgba(255, 255, 255, 255), 0.12)
        } else {
            base
        };
        let switch = matches!(
            action,
            Action::ToggleSystemProxy
                | Action::ToggleTun
                | Action::ToggleAutostart
                | Action::ToggleAutoconnect
                | Action::ToggleRulesOnly
                | Action::ToggleIsolateLocalProxy
                | Action::ToggleLanGateway
        );
        if !switch {
            self.b.fill_rect(r, color, 10.0);
            self.b.stroke_rect(
                r,
                if primary {
                    ACCENT.with_opacity(0.3)
                } else if hovered {
                    MUTED.with_opacity(0.55)
                } else {
                    LINE.with_opacity(0.7)
                },
                1.0,
                10.0,
            );
        }
        let translated = i18n::tr(self.language, label).into_owned();
        let size = 13.0;
        let text_width = self
            .text_width(&translated, size, true)
            .min((w - 24.0).max(0.0));
        self.fitted_text(
            x + (w - text_width) / 2.0,
            y + 10.0 + if pressed { 1.0 } else { 0.0 },
            text_width,
            &translated,
            size,
            if !enabled {
                MUTED
            } else if primary && selection {
                ACCENT
            } else if primary {
                BG
            } else {
                TEXT
            },
            true,
        );
        if enabled {
            self.hits.push((r, action));
        } else {
            let reason = self.disabled_reason(action);
            self.disabled_hits.push((r, reason));
        }
    }
    fn text_width(&mut self, value: &str, size: f64, bold: bool) -> f64 {
        let key = (value.to_owned(), size.to_bits(), bold);
        if let Some(layout) = self.cache.0.get(&key) {
            return layout.metrics.size.width.0;
        }
        let style = TextStyle {
            family: FontFamily::Named(
                if cfg!(target_os = "macos") {
                    "Helvetica Neue"
                } else if cfg!(target_os = "linux") {
                    "DejaVu Sans"
                } else {
                    "Segoe UI"
                }
                .into(),
            ),
            weight: if bold {
                FontWeight::Semibold
            } else {
                FontWeight::Regular
            },
            font_size: LogicalPx(size),
            line_height: LogicalPx(size * 1.4),
            ..TextStyle::default()
        };
        let layout = Arc::new(self.text.shape(value, &style, None));
        let width = layout.metrics.size.width.0;
        if self.cache.0.len() >= 512 {
            self.cache.0.clear();
        }
        self.cache.0.insert(key, layout);
        width
    }

    fn badge_sized(&mut self, x: f64, y: f64, label: &str, active: bool, width: f64) {
        self.rect(
            x,
            y,
            width,
            26.0,
            if active {
                SOFT
            } else {
                Color::rgba(37, 43, 54, 255)
            },
            13.0,
        );
        self.text(
            x + 8.0,
            y + 4.5,
            label,
            11.5,
            if active { ACCENT } else { MUTED },
            false,
        );
    }
    fn badge(&mut self, x: f64, y: f64, label: &str, active: bool) {
        self.badge_sized(x, y, label, active, if active { 110.0 } else { 116.0 });
    }
    fn draw_availability_bars(
        &mut self,
        x: f64,
        y: f64,
        node: &multilink_core::Node,
        connected: bool,
    ) {
        let bar_count = 6;
        let bar_w = 3.5;
        let bar_gap = 2.0;
        let max_h = 13.0;
        let base_y = y + max_h;

        let samples: Vec<Option<u16>> = if !node.quality.history.is_empty() {
            let skip = node.quality.history.len().saturating_sub(bar_count);
            node.quality
                .history
                .iter()
                .skip(skip)
                .map(|&d| if d > 0 { Some(d) } else { None })
                .collect()
        } else if let Some(d) = node.delay.filter(|_| connected && node.enabled) {
            vec![Some(d as u16); bar_count.min(3)]
        } else {
            Vec::new()
        };

        for i in 0..bar_count {
            let bx = x + i as f64 * (bar_w + bar_gap);
            let sample = if samples.len() < bar_count {
                let pad = bar_count - samples.len();
                if i < pad {
                    None
                } else {
                    Some(samples[i - pad])
                }
            } else {
                Some(samples[i])
            };

            let (bh, color) = match sample {
                Some(Some(delay)) => {
                    if delay < 120 {
                        (13.0, ACCENT)
                    } else if delay < 250 {
                        (10.0, ACCENT)
                    } else if delay < 450 {
                        (7.0, WARNING)
                    } else {
                        (5.0, DANGER)
                    }
                }
                Some(None) => (3.0, DANGER),
                None => (2.5, Color::rgba(50, 60, 75, 255)),
            };

            self.rect(bx, base_y - bh, bar_w, bh, color, 1.0);
        }
    }
}
pub(crate) fn shortened(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s.to_owned()
    }
}
fn bytes(value: f64) -> String {
    if value >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", value / (1024.0 * 1024.0 * 1024.0))
    } else if value >= 1024.0 * 1024.0 {
        format!("{:.1} MB", value / (1024.0 * 1024.0))
    } else {
        format!("{:.1} KB", value / 1024.0)
    }
}

fn draw_qr(c: &mut Canvas<'_>, x: f64, y: f64, size: f64, data: &str) {
    if let Ok(code) = qrcode::QrCode::new(data.as_bytes()) {
        let width = code.width();
        if width > 0 {
            let padding = 10.0;
            let qr_size = size - padding * 2.0;
            let cell = qr_size / width as f64;
            c.rect(x, y, size, size, Color::rgba(255, 255, 255, 255), 8.0);
            for cy in 0..width {
                for cx in 0..width {
                    if code[(cx, cy)] == qrcode::Color::Dark {
                        let px = x + padding + cx as f64 * cell;
                        let py = y + padding + cy as f64 * cell;
                        c.rect(
                            px,
                            py,
                            cell.ceil(),
                            cell.ceil(),
                            Color::rgba(0, 0, 0, 255),
                            0.0,
                        );
                    }
                }
            }
            return;
        }
    }
    c.rect(x, y, size, size, SOFT, 8.0);
    c.text(x + 20.0, y + size / 2.0, "QR Code", 14.0, MUTED, false);
}

impl App {
    pub(super) fn paint(&mut self, w: f64, h: f64) -> PaintList {
        let language = self.language();
        self.search_input_rect = None;
        let server_query = self.search_edits[0].text().to_owned();
        let rule_query = self.search_edits[1].text().to_owned();
        let server_matches = self
            .settings
            .nodes
            .iter()
            .filter(|n| search::node_matches(n, &server_query))
            .count();
        let mut rule_total = 0;
        let route_rows: Vec<_> = if self.page == Page::Routing {
            let hidden: std::collections::HashSet<_> = self
                .settings
                .rule_groups
                .iter()
                .flat_map(|group| group.iter().skip(1))
                .collect();
            self.settings
                .rules
                .iter()
                .enumerate()
                .filter(|(_, rule)| !hidden.contains(&multilink_core::rule_key(rule)))
                .inspect(|_| rule_total += 1)
                .filter(|(_, rule)| search::rule_matches(&self.settings, rule, &rule_query))
                .collect()
        } else {
            Vec::new()
        };
        #[cfg(target_os = "macos")]
        let app_badges: std::collections::HashMap<String, macos::ApplicationBadge> = {
            let mut candidates: Vec<&str> = route_rows
                .iter()
                .skip(self.offset)
                .take(12)
                .filter_map(|(_, r)| r.split(',').nth(1))
                .collect();
            candidates.push(self.edit.text().trim());
            let cache = &mut self.application_badges;
            candidates
                .into_iter()
                .filter_map(|value| {
                    macos::badge_for_rule(value, cache).map(|badge| (value.to_owned(), badge))
                })
                .collect()
        };
        let count = match self.page {
            Page::Servers => server_matches,
            Page::Dashboard => self.settings.nodes.len(),
            Page::Routing => {
                if self.show_antigravity_patches {
                    0
                } else {
                    route_rows.len()
                }
            }
            Page::Subscriptions => self.settings.subscriptions.len(),
            Page::Help => help::COUNT,
            Page::Settings => {
                let total_content_height: f64 = 1208.0;
                let step: f64 = 35.0;
                (total_content_height / step).ceil() as usize
            }
            _ => 0,
        };
        let (bar_x, top, height, visible) = match self.page {
            Page::Servers => (
                w - 48.0,
                300.0,
                (h - 403.0).max(40.0),
                ((h - 392.0) / 59.0).floor().max(1.0) as usize,
            ),
            Page::Routing => (
                w - 48.0,
                432.0,
                (h - 542.0).max(40.0),
                ((h - 538.0) / 60.0).floor().max(1.0) as usize,
            ),
            Page::Subscriptions => (
                w - 48.0,
                323.0,
                (h - 426.0).max(40.0),
                ((h - 424.0) / 116.0).floor().max(1.0) as usize,
            ),
            Page::Dashboard => (
                w - 48.0,
                548.0,
                (h - 652.0).max(35.0),
                (((h - 595.0).max(100.0) - 47.0) / 59.0).floor().max(1.0) as usize,
            ),
            Page::Help => (w - 48.0, 154.0, (h - 330.0).max(40.0), 1),
            Page::Settings => {
                let step: f64 = 35.0;
                let visible_height = (h - 200.0).max(80.0);
                (
                    w - 24.0,
                    120.0,
                    (h - 205.0).max(40.0),
                    (visible_height / step).floor().max(1.0) as usize,
                )
            }
            _ => (w - 48.0, 0.0, 0.0, 1),
        };
        self.offset = self.offset.min(count.saturating_sub(visible));
        self.scroll_bar = if !self.compact && self.modal.is_none() {
            scrolling::ScrollBar::new(
                LogicalRect::from_xywh(bar_x, top, 6.0, height),
                count,
                visible,
                self.offset,
            )
        } else {
            None
        };
        let rule_targets = if self
            .modal
            .as_ref()
            .is_some_and(|modal| *modal != Modal::Import)
        {
            self.rule_targets()
        } else {
            Vec::new()
        };
        let mut c = Canvas {
            language,
            tooltip: None,
            b: PaintBuilder::with_viewport(LogicalRect::from_xywh(0.0, 0.0, w, h)),
            text: &mut self.text,
            cache: &mut self.text_cache,
            hover: self.hover,
            pressed: self.pressed,
            locked: self.connected || self.busy,
            busy: self.busy,
            hits: Vec::new(),
            disabled_hits: Vec::new(),
        };
        if self.compact {
            let tun_active = self.connected && self.settings.tun;
            let mode_accent = if tun_active {
                Color::rgba(241, 194, 92, 255)
            } else {
                ACCENT
            };
            let mode_soft = if tun_active {
                Color::rgba(52, 43, 25, 255)
            } else {
                SOFT
            };
            c.rect(0.0, 0.0, w, h, BG, 0.0);
            c.b.image(
                LogicalRect::from_xywh(21.0, 16.0, 36.0, 36.0),
                64,
                64,
                self.logo.clone(),
            );
            c.text(67.0, 23.0, "EVERTY  /  MULTILINK", 12.0, MUTED, true);
            c.text(
                24.0,
                66.0,
                if self.connected {
                    "Подключено"
                } else {
                    "Не подключено"
                },
                24.0,
                TEXT,
                true,
            );
            c.text(
                24.0,
                104.0,
                if self.connected {
                    "Ваши маршруты активны"
                } else {
                    "Безопасный доступ в один клик"
                },
                13.0,
                MUTED,
                false,
            );
            let size = 154.0;
            let x = (w - size) / 2.0;
            let y = 155.0;
            let circle = LogicalRect::from_xywh(x, y, size, size);
            if tun_active {
                let elapsed = self
                    .started
                    .map(|time| time.elapsed().as_secs_f64())
                    .unwrap_or(0.0);
                for offset in [0.0, 0.5] {
                    let phase = (elapsed / 2.8 + offset).fract();
                    let spread = 4.0 + phase * 14.0;
                    c.b.stroke_rect(
                        LogicalRect::from_xywh(
                            x - spread,
                            y - spread,
                            size + spread * 2.0,
                            size + spread * 2.0,
                        ),
                        mode_accent.with_opacity(((1.0 - phase) * 0.25) as f32),
                        1.5,
                        size / 2.0 + spread,
                    );
                }
                c.rect(w - 96.0, 73.0, 72.0, 25.0, mode_soft, 12.5);
                c.text(w - 76.0, 77.0, "TUN", 12.0, mode_accent, true);
            }
            let hovered = c.hover == Some(Action::Connect);
            c.b.fill_rect(
                circle,
                if self.connected { mode_soft } else { PANEL },
                size / 2.0,
            );
            c.b.stroke_rect(
                circle,
                if self.connected || hovered {
                    mode_accent
                } else {
                    LINE
                },
                2.0,
                size / 2.0,
            );
            c.centered_text(
                x + size / 2.0,
                y + size / 2.0,
                "⏻",
                48.0,
                if self.connected || hovered {
                    mode_accent
                } else {
                    TEXT
                },
            );
            if !self.busy {
                c.hits.push((circle, Action::Connect));
            }
            c.text(
                w / 2.0 - 57.0,
                330.0,
                if self.busy {
                    "Подождите…"
                } else if self.connected {
                    "Отключиться"
                } else {
                    "Подключиться"
                },
                15.0,
                TEXT,
                true,
            );
            let elapsed = self.started.map(|time| time.elapsed().as_secs());
            let timer = elapsed
                .map(|seconds| {
                    format!(
                        "Время подключения  {:02}:{:02}:{:02}",
                        seconds / 3600,
                        (seconds / 60) % 60,
                        seconds % 60
                    )
                })
                .unwrap_or_else(|| "Время подключения  —".into());
            c.text(w / 2.0 - 92.0, 360.0, &timer, 12.0, MUTED, false);
            let compact_notice = i18n::tr(language, &self.notice);
            c.fitted_text(
                24.0,
                h - 116.0,
                w - 48.0,
                compact_notice.lines().next().unwrap_or_default(),
                11.0,
                MUTED,
                false,
            );
            c.button(
                24.0,
                h - 76.0,
                w - 48.0,
                "Расширенные настройки  →",
                Action::Expanded,
                false,
            );
            self.hits = c.hits;
            return c.b.finish();
        }
        c.rect(0.0, 0.0, w, h, BG, 0.0);
        c.rect(0.0, 0.0, 226.0, h, SIDE, 0.0);
        c.rect(225.0, 0.0, 1.0, h, LINE.with_opacity(0.45), 0.0);
        c.b.image(
            LogicalRect::from_xywh(24.0, 29.0, 36.0, 36.0),
            64,
            64,
            self.logo.clone(),
        );
        c.text(72.0, 27.0, "EVERTY", 11.0, MUTED, true);
        c.text(71.0, 42.0, "MultiLink", 20.0, TEXT, true);
        c.text(26.0, 105.0, "РАБОЧЕЕ ПРОСТРАНСТВО", 10.0, MUTED, true);
        for (i, (page, icon, label)) in [
            (Page::Dashboard, "◈", "Обзор"),
            (Page::Servers, "≡", "Серверы"),
            (Page::Subscriptions, "↗", "Подписки"),
            (Page::Routing, "⇄", "Маршрутизация"),
            (Page::Statistics, "⌁", "Статистика"),
            (Page::Settings, "⚙", "Настройки"),
            (Page::About, "ⓘ", "О нас"),
            (Page::Help, "", "Инструкция"),
        ]
        .iter()
        .enumerate()
        {
            let y = 136.0 + i as f64 * 48.0;
            let active = self.page == *page;
            let hovered = c.hover == Some(Action::Nav(*page));
            if hovered && !active {
                c.rect(16.0, y, 194.0, 42.0, Color::rgba(27, 35, 44, 255), 7.0);
            }
            if active {
                c.rect(16.0, y, 194.0, 42.0, SOFT, 10.0);
                c.rect(16.0, y + 12.0, 3.0, 17.0, ACCENT, 1.5);
            }
            let _ = icon;
            c.b.icon(
                IconId(match page {
                    Page::Dashboard => 17,
                    Page::Access => 18,
                    Page::Servers => 16,
                    Page::Subscriptions => 4,
                    Page::Routing => 14,
                    Page::Statistics => 19,
                    Page::Settings => 15,
                    Page::About => 13,
                    Page::Help => 20,
                }),
                LogicalRect::from_xywh(28.0, y + 11.0, 19.0, 19.0),
                if active { ACCENT } else { MUTED },
            );
            c.text(
                62.0,
                y + 10.0,
                label,
                14.0,
                if active { ACCENT } else { MUTED },
                active,
            );
            c.hits.push((
                LogicalRect::from_xywh(16.0, y, 194.0, 42.0),
                Action::Nav(*page),
            ));
        }
        c.text(
            26.0,
            h - 43.0,
            concat!("Everty · ", env!("CARGO_PKG_VERSION")),
            11.0,
            MUTED,
            false,
        );
        let x = 272.0;
        let width = w - x - 40.0;
        let (title, sub) = match self.page {
            Page::Dashboard => ("Обзор сети", "Все маршруты под контролем."),
            Page::Access => ("Мой доступ", "Активация и срок подписки Everty."),
            Page::Servers => ("Серверы", "Управляйте узлами и доступностью маршрутов."),
            Page::Subscriptions => ("Подписки", "Одна ссылка — весь ваш серверный пул."),
            Page::Routing => (
                "Маршрутизация",
                "Удобные исключения для доменов, IP и подсетей.",
            ),
            Page::Statistics => (
                "Статистика",
                "Скорость, расход трафика и события подключения.",
            ),
            Page::Settings => ("Настройки", "Параметры подключения и состояние приложения."),
            Page::About => (
                "О нас",
                "Everty MultiLink · один клиент для ваших подключений.",
            ),
            Page::Help => ("Инструкция", "Пошаговые ответы: что включить и зачем."),
        };
        c.text(x, 28.0, title, 28.0, TEXT, true);
        if let Some(ver) = &self.update_available {
            c.button(
                w - 510.0,
                32.0,
                165.0,
                &format!("⚡ Доступно {ver}"),
                Action::OpenUpdateLink,
                true,
            );
        }
        c.button(w - 304.0, 32.0, 128.0, "Компактно", Action::Compact, false);
        c.text(x, 69.0, sub, 13.0, MUTED, false);
        c.badge(
            w - 156.0,
            37.0,
            if self.connected {
                "● Подключено"
            } else {
                "○ Отключено"
            },
            self.connected,
        );
        c.line(x, 105.0, width);
        match self.page {
            Page::Help => {
                let (title, body) = help::section(language, self.offset);
                c.card(x, 128.0, width, h - 225.0);
                c.text(x + 24.0, 155.0, title, 20.0, TEXT, true);
                let style = TextStyle {
                    family: FontFamily::Named(
                        if cfg!(target_os = "macos") {
                            "Helvetica Neue"
                        } else if cfg!(target_os = "linux") {
                            "DejaVu Sans"
                        } else {
                            "Segoe UI"
                        }
                        .into(),
                    ),
                    font_size: LogicalPx(14.0),
                    line_height: LogicalPx(22.0),
                    ..TextStyle::default()
                };
                let layout = Arc::new(c.text.shape(body, &style, Some(LogicalPx(width - 64.0))));
                c.b.push_clip(LogicalRect::from_xywh(
                    x + 24.0,
                    201.0,
                    width - 64.0,
                    h - 365.0,
                ));
                c.b.text(LogicalPoint::new(x + 24.0, 201.0), layout, MUTED);
                let _ = c.b.pop_clip();
                c.text(
                    x + 24.0,
                    h - 135.0,
                    &format!("Раздел {} / {}", self.offset + 1, help::COUNT),
                    12.0,
                    MUTED,
                    false,
                );
                if self.offset > 0 {
                    c.button(
                        w - 328.0,
                        h - 149.0,
                        130.0,
                        "Назад",
                        Action::HelpSection(self.offset - 1),
                        false,
                    );
                }
                if self.offset + 1 < help::COUNT {
                    c.button(
                        w - 186.0,
                        h - 149.0,
                        130.0,
                        "Далее",
                        Action::HelpSection(self.offset + 1),
                        true,
                    );
                }
            }
            Page::Access => {
                c.card(x, 128.0, width, 228.0);
                c.b.icon(
                    IconId(18),
                    LogicalRect::from_xywh(x + 24.0, 157.0, 32.0, 32.0),
                    ACCENT,
                );
                let active = self
                    .settings
                    .access
                    .as_ref()
                    .filter(|a| !a.blocked && a.expires_at > multilink_core::unix_now());
                c.text(
                    x + 76.0,
                    157.0,
                    if active.is_some() {
                        "Подписка активна"
                    } else if self.settings.access.is_some() {
                        "Доступ приостановлен"
                    } else {
                        "Ваш личный доступ"
                    },
                    23.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    215.0,
                    if let Some(a) = active {
                        &a.name
                    } else {
                        "Введите ключ из 6 символов, полученный от администратора."
                    },
                    14.0,
                    MUTED,
                    false,
                );
                if let Some(a) = &self.settings.access {
                    let date = chrono::DateTime::from_timestamp(a.expires_at as i64, 0)
                        .map(|d| {
                            d.with_timezone(&chrono::FixedOffset::east_opt(10800).unwrap())
                                .format("%d.%m.%Y · %H:%M UTC+3")
                                .to_string()
                        })
                        .unwrap_or_else(|| "—".into());
                    c.text(
                        x + 24.0,
                        248.0,
                        &format!("Доступ до {date}"),
                        14.0,
                        if active.is_some() { ACCENT } else { MUTED },
                        true,
                    );
                } else {
                    c.text(
                        x + 24.0,
                        248.0,
                        "Срок подписки начнётся с момента активации.",
                        13.0,
                        MUTED,
                        false,
                    );
                }
                c.button(
                    x + 24.0,
                    297.0,
                    220.0,
                    if self.settings.access.is_some() {
                        "Активировать новый ключ"
                    } else {
                        "Ввести ключ"
                    },
                    Action::ActivateAccess,
                    true,
                );
                if self.settings.access.is_some() {
                    c.icon_button(
                        x + 258.0,
                        297.0,
                        3,
                        Action::RefreshAccess,
                        "Обновить доступ и серверы",
                    );
                }
                c.card(x, 379.0, width, 146.0);
                c.text(
                    x + 24.0,
                    400.0,
                    "Добавьте подписку или сервер",
                    17.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    437.0,
                    "Ключ активируется один раз. Повторно вводить его при запуске не нужно.",
                    13.0,
                    MUTED,
                    false,
                );
                c.text(
                    x + 24.0,
                    470.0,
                    "Есть своя ссылка или сервер? Добавьте их во вкладке «Подписки».",
                    13.0,
                    MUTED,
                    false,
                );
                if self.settings.pending_activation.is_some() {
                    c.text(
                        x,
                        548.0,
                        "Активация не завершена. Откройте ввод ключа и повторите запрос.",
                        13.0,
                        ACCENT,
                        false,
                    );
                }
            }
            Page::Dashboard => {
                c.card(x, 128.0, width, 152.0);
                c.rect(x + 24.0, 151.0, 42.0, 42.0, SOFT, 12.0);
                c.text(x + 34.0, 157.0, "⇄", 24.0, ACCENT, true);
                c.text(
                    x + 78.0,
                    151.0,
                    if self.connected {
                        "Маршруты активны"
                    } else {
                        "Готов к подключению"
                    },
                    19.0,
                    TEXT,
                    true,
                );
                c.fitted_text(
                    x + 78.0,
                    184.0,
                    (width - 318.0).max(1.0),
                    if self.connected {
                        "Трафик распределяется между доступными узлами"
                    } else if !self.settings.nodes.is_empty() {
                        "Нажмите «Подключиться», чтобы включить VPN"
                    } else {
                        "Добавьте серверы и запустите защищённый маршрут"
                    },
                    13.0,
                    MUTED,
                    false,
                );
                c.button(
                    w - 233.0,
                    157.0,
                    169.0,
                    if self.busy {
                        "Подождите…"
                    } else if self.connected {
                        "Отключиться"
                    } else {
                        "Подключиться →"
                    },
                    Action::Connect,
                    true,
                );
                c.line(x + 24.0, 216.0, width - 44.0);
                c.text(
                    x + 24.0,
                    237.0,
                    if self.settings.tun {
                        "TUN · IPv4"
                    } else if self.settings.system_proxy {
                        "СИСТЕМНЫЙ ПРОКСИ"
                    } else {
                        "ЛОКАЛЬНЫЙ ПРОКСИ"
                    },
                    10.0,
                    MUTED,
                    true,
                );
                c.text(
                    x + 175.0,
                    233.0,
                    if self.connected {
                        "Подключение активно"
                    } else {
                        "Ожидание подключения"
                    },
                    14.0,
                    TEXT,
                    false,
                );
                c.text(x + width - 295.0, 237.0, "", 11.0, MUTED, false);
                c.text(
                    x + width - 137.0,
                    237.0,
                    if self.connected && self.settings.tun && self.system_proxy_active {
                        "● TUN + Proxy"
                    } else if self.connected && self.settings.tun {
                        "● TUN"
                    } else if self.system_proxy_active {
                        "● System Proxy"
                    } else {
                        ""
                    },
                    11.0,
                    ACCENT,
                    false,
                );
                let gap = 16.0;
                let cw = (width - 2.0 * gap) / 3.0;
                for (i, (label, value, detail)) in [
                    (
                        "СЕРВЕРЫ В ПУЛЕ",
                        format!(
                            "{} / {}",
                            self.settings.nodes.iter().filter(|n| n.enabled).count(),
                            self.settings.nodes.len()
                        ),
                        "включено / импортировано".to_owned(),
                    ),
                    (
                        "↓  ЗАГРУЗКА",
                        if self.connected {
                            format!("{}/s", bytes(self.metrics.down_rate))
                        } else {
                            "—".into()
                        },
                        "текущая скорость".into(),
                    ),
                    (
                        "↑  ОТДАЧА",
                        if self.connected {
                            format!("{}/s", bytes(self.metrics.up_rate))
                        } else {
                            "—".into()
                        },
                        "текущая скорость".into(),
                    ),
                ]
                .iter()
                .enumerate()
                {
                    let cx = x + i as f64 * (cw + gap);
                    c.card(cx, 300.0, cw, 125.0);
                    c.text(cx + 24.0, 317.0, label, 11.0, MUTED, true);
                    c.text(
                        cx + 24.0,
                        343.0,
                        value,
                        29.0,
                        if i == 1 { ACCENT } else { TEXT },
                        true,
                    );
                    c.text(cx + 24.0, 393.0, detail, 11.0, MUTED, false);
                }
                c.text(x, 450.0, "Пул серверов", 18.0, TEXT, true);
                c.text(
                    x + 170.0,
                    455.0,
                    &format!("{} узлов", self.settings.nodes.len()),
                    12.0,
                    MUTED,
                    false,
                );
                c.button(
                    w - 196.0,
                    444.0,
                    156.0,
                    "Все серверы →",
                    Action::Nav(Page::Servers),
                    false,
                );
                server_list(
                    &mut c,
                    &self.settings,
                    self.connected,
                    self.offset,
                    x,
                    500.0,
                    width,
                    (h - 595.0).max(100.0),
                    "",
                );
            }
            Page::Servers => {
                c.text(
                    x,
                    137.0,
                    &format!(
                        "{} серверов · {} включено",
                        self.settings.nodes.len(),
                        self.settings.nodes.iter().filter(|n| n.enabled).count()
                    ),
                    15.0,
                    TEXT,
                    true,
                );
                c.icon_label_button(w - 165.0, 128.0, 125.0, 5, "Добавить", Action::Import, true);
                c.icon_button(
                    w - 217.0,
                    128.0,
                    21,
                    Action::OpenLanSync,
                    "Принять серверы по QR / Wi-Fi",
                );
                c.icon_button(
                    w - 269.0,
                    128.0,
                    10,
                    Action::RankServers,
                    "Сортировать по оценке",
                );
                c.icon_button(
                    w - 321.0,
                    128.0,
                    9,
                    Action::DisableAllServers,
                    "Выключить все серверы",
                );
                c.icon_button(
                    w - 373.0,
                    128.0,
                    8,
                    Action::EnableAllServers,
                    "Включить все серверы",
                );
                let rect = search_field(
                    &mut c,
                    &self.search_edits[0],
                    &mut self.search_view,
                    &mut self.search_scroll,
                    self.search_focused && self.modal.is_none(),
                    self.caret_on,
                    LogicalRect::from_xywh(x, 184.0, width, 44.0),
                    "Поиск по названию, адресу или протоколу",
                    server_matches,
                    self.settings.nodes.len(),
                );
                if self.modal.is_none() {
                    self.search_input_rect = Some(rect);
                }
                server_list(
                    &mut c,
                    &self.settings,
                    self.connected,
                    self.offset,
                    x,
                    252.0,
                    width,
                    h - 345.0,
                    &server_query,
                );
            }
            Page::Subscriptions => {
                c.card(x, 128.0, width, 118.0);
                c.text(x + 24.0, 150.0, "Источники серверов", 20.0, TEXT, true);
                c.text(
                    x + 24.0,
                    190.0,
                    "Ваши ссылки подписок и отдельные серверы.",
                    12.0,
                    MUTED,
                    false,
                );
                c.text(
                    x + 24.0,
                    218.0,
                    if self.subscription_changes_pending {
                        "Новый список серверов применится при следующем подключении."
                    } else {
                        "Автообновление при запуске и каждые 6 часов."
                    },
                    12.0,
                    MUTED,
                    false,
                );
                c.button(w - 189.0, 152.0, 125.0, "+ Добавить", Action::Import, true);
                c.button(
                    w - 326.0,
                    152.0,
                    125.0,
                    "Принять QR",
                    Action::OpenLanSync,
                    false,
                );
                let manual = self
                    .settings
                    .nodes
                    .iter()
                    .filter(|n| n.manually_added)
                    .count();
                c.text(
                    x,
                    273.0,
                    &format!(
                        "Подписок: {} · Серверов вручную: {manual}",
                        self.settings.subscriptions.len()
                    ),
                    14.0,
                    TEXT,
                    true,
                );
                c.card(x, 309.0, width, h - 403.0);
                if self.settings.subscriptions.is_empty() {
                    c.text(
                        x + 24.0,
                        335.0,
                        "Добавьте HTTPS-ссылку подписки",
                        19.0,
                        TEXT,
                        true,
                    );
                    c.text(x + 24.0, 375.0, "У старых импортов ссылка не сохранялась. Добавьте её заново для обновления.", 12.0, MUTED, false);
                    c.text(
                        x + 24.0,
                        408.0,
                        "Существующие серверы останутся в библиотеке.",
                        12.0,
                        MUTED,
                        false,
                    );
                    c.button(
                        x + 24.0,
                        456.0,
                        224.0,
                        "+ Добавить подписку",
                        Action::Import,
                        true,
                    );
                }
                for (position, source) in self
                    .settings
                    .subscriptions
                    .iter()
                    .enumerate()
                    .skip(self.offset)
                    .take(((h - 424.0) / 116.0).max(1.0) as usize)
                {
                    let y = 323.0 + (position - self.offset) as f64 * 116.0;
                    let count = self
                        .settings
                        .nodes
                        .iter()
                        .filter(|n| n.subscription_ids.contains(&source.id))
                        .count();
                    c.fitted_text(
                        x + 24.0,
                        y + 4.0,
                        width - 115.0,
                        &source.name,
                        16.0,
                        TEXT,
                        true,
                    );
                    let age = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs()
                        .saturating_sub(source.updated_at);
                    let refreshed = if self.refreshing_subscription == Some(source.id) {
                        "обновляется…".into()
                    } else if self.subscription_errors.contains(&source.id) {
                        "ошибка обновления".into()
                    } else if source.updated_at == 0 {
                        "ещё не обновлялась".into()
                    } else if age < 60 {
                        "обновлено только что".into()
                    } else if age < 3600 {
                        format!("обновлено {} мин. назад", age / 60)
                    } else {
                        format!("обновлено {} ч. назад", age / 3600)
                    };
                    c.text(
                        x + 24.0,
                        y + 26.0,
                        &shortened(
                            &format!(
                                "{} · {count} серверов · {refreshed}",
                                multilink_core::subscription_host(&source.url),
                            ),
                            95,
                        ),
                        12.0,
                        MUTED,
                        false,
                    );
                    if self.refreshing_subscription != Some(source.id) {
                        c.icon_button(
                            x + width - 70.0,
                            y,
                            3,
                            Action::RefreshSubscription(source.id),
                            "Обновить подписку",
                        );
                    } else {
                        c.text(x + width - 65.0, y + 10.0, "…", 16.0, MUTED, true);
                    }
                    c.button(
                        x + 24.0,
                        y + 53.0,
                        110.0,
                        "Название",
                        Action::RenameSubscription(source.id),
                        false,
                    );
                    if let Some(expiry) = source.expires_at {
                        let now = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_secs();
                        let label = if expiry <= now {
                            "⚠️ Срок истёк".into()
                        } else {
                            let days = (expiry - now).div_ceil(86400);
                            let date_str = chrono::DateTime::from_timestamp(expiry as i64, 0)
                                .map(|dt| dt.format("%d.%m.%Y").to_string())
                                .unwrap_or_default();
                            if !date_str.is_empty() {
                                format!("⏳ {days} дн. (до {date_str})")
                            } else {
                                format!("⏳ Осталось: {days} дн.")
                            }
                        };
                        c.text(
                            x + width - 250.0,
                            y + 65.0,
                            &label,
                            12.0,
                            if expiry <= now { MUTED } else { ACCENT },
                            false,
                        );
                    }
                    let (label, action) = ("Изменить URL", Action::EditSubscriptionUrl(source.id));
                    c.button(x + 140.0, y + 53.0, 130.0, label, action, false);
                    c.button(
                        x + 278.0,
                        y + 53.0,
                        126.0,
                        "Поделиться",
                        Action::ShareSubscription(source.id),
                        false,
                    );
                    c.icon_button(
                        x + 412.0,
                        y + 53.0,
                        2,
                        Action::DeleteSubscription(source.id),
                        "Удалить",
                    );
                    c.line(x + 18.0, y + 104.0, width - 36.0);
                }
            }
            Page::About => {
                c.card(x, 128.0, width, 410.0);
                c.b.image(
                    LogicalRect::from_xywh(x + 28.0, 161.0, 72.0, 72.0),
                    64,
                    64,
                    self.logo.clone(),
                );
                c.text(x + 125.0, 166.0, "Everty MultiLink", 28.0, TEXT, true);
                c.text(
                    x + 125.0,
                    209.0,
                    concat!("Версия ", env!("CARGO_PKG_VERSION")),
                    13.0,
                    MUTED,
                    false,
                );
                c.line(x + 28.0, 261.0, width - 56.0);
                c.text(x + 28.0, 285.0, "АВТОР", 11.0, MUTED, true);
                c.text(x + 28.0, 310.0, "Arthur Valiev", 23.0, TEXT, true);
                c.text(
                    x + 28.0,
                    350.0,
                    "Проект, открытые разработки и экосистема Everty",
                    14.0,
                    MUTED,
                    false,
                );
                let button_w = (width - 56.0 - 24.0) / 3.0;
                for (i, (label, action, primary)) in [
                    ("Поддержать ↗", Action::OpenDonate, true),
                    ("Everty ↗", Action::OpenAboutSite, false),
                    ("GitHub ↗", Action::OpenGitHub, false),
                ]
                .into_iter()
                .enumerate()
                {
                    c.button(
                        x + 28.0 + i as f64 * (button_w + 12.0),
                        392.0,
                        button_w,
                        label,
                        action,
                        primary,
                    );
                }
                c.text(
                    x + 28.0,
                    455.0,
                    if cfg!(target_os = "macos") {
                        "Rust + EvertyUI · сетевое ядро Mihomo · macOS"
                    } else {
                        "Rust + EvertyUI · Mihomo · Windows, macOS, Linux, Android & TV"
                    },
                    12.0,
                    MUTED,
                    false,
                );
            }
            Page::Routing => {
                let card_w = width;
                if !self.show_antigravity_patches {
                    c.card(x, 128.0, card_w, 110.0);
                    c.text(x + 24.0, 150.0, "ПОЛИТИКА МАРШРУТИЗАЦИИ", 10.0, MUTED, true);
                    c.text(
                        x + 24.0,
                        174.0,
                        self.settings.policy.label(),
                        22.0,
                        TEXT,
                        true,
                    );
                    c.text(
                        x + 24.0,
                        209.0,
                        policy_detail(self.settings.policy),
                        12.0,
                        MUTED,
                        false,
                    );
                    c.icon_button(
                        w - 104.0,
                        166.0,
                        14,
                        Action::Policy,
                        "Сменить алгоритм выбора сервера",
                    );
                    c.icon_button(
                        w - 200.0,
                        166.0,
                        7,
                        Action::ImportRoutes,
                        "Импортировать правила из файла",
                    );
                    c.icon_button(
                        w - 152.0,
                        166.0,
                        6,
                        Action::ExportRoutes,
                        "Экспортировать правила в файл",
                    );
                    c.button(
                        w - 404.0, 166.0, 190.0,
                        if self.settings.route_failover { "Резерв правил · Вкл" } else { "Резерв правил · Выкл" },
                        Action::ToggleRuleFailover, self.settings.route_failover,
                    );
                }
                let toolbar_y = if self.show_antigravity_patches {
                    128.0
                } else {
                    264.0
                };
                c.button(
                    x,
                    toolbar_y,
                    115.0,
                    "Правила",
                    Action::ShowAntigravityPatches(false),
                    !self.show_antigravity_patches,
                );
                #[cfg(any(windows, target_os = "macos"))]
                c.button(
                    x + 123.0,
                    toolbar_y,
                    105.0,
                    "Патчи",
                    Action::ShowAntigravityPatches(true),
                    self.show_antigravity_patches,
                );
                if !self.show_antigravity_patches {
                    c.icon_label_button(
                        w - 175.0,
                        264.0,
                        135.0,
                        5,
                        "Правило",
                        Action::AddRule,
                        true,
                    );
                    c.icon_button(
                        w - 227.0,
                        264.0,
                        24,
                        Action::AddRuDomains,
                        "Российские сайты",
                    );
                    c.icon_button(
                        w - 279.0,
                        264.0,
                        12,
                        Action::AddProcessRule,
                        "Добавить правило для приложения",
                    );
                    c.icon_button(
                        w - 331.0,
                        264.0,
                        25,
                        Action::AddAntigravity,
                        "Правило для Antigravity",
                    );
                    c.icon_button(
                        w - 383.0, 264.0, 26, Action::AddYoutube,
                        "Шаблон YouTube · видео, изображения и API",
                    );
                    let rect = search_field(
                        &mut c,
                        &self.search_edits[1],
                        &mut self.search_view,
                        &mut self.search_scroll,
                        self.search_focused && self.modal.is_none(),
                        self.caret_on,
                        LogicalRect::from_xywh(x, 320.0, width, 44.0),
                        "Поиск по правилу, приложению, заметке или маршруту",
                        route_rows.len(),
                        rule_total,
                    );
                    if self.modal.is_none() {
                        self.search_input_rect = Some(rect);
                    }
                }
                c.card(
                    x,
                    if self.show_antigravity_patches {
                        200.0
                    } else {
                        380.0
                    },
                    card_w,
                    h - if self.show_antigravity_patches {
                        294.0
                    } else {
                        474.0
                    },
                );
                if self.show_antigravity_patches {
                    c.text(x + 24.0, 224.0, "Патчи Antigravity", 18.0, TEXT, true);
                    c.text(
                        x + 24.0,
                        254.0,
                        "Проверка компонентов и резервные копии.",
                        12.0,
                        MUTED,
                        false,
                    );
                    c.button(
                        w - 200.0,
                        220.0,
                        140.0,
                        if self.antigravity_patch_busy {
                            "Проверка…"
                        } else {
                            "Проверить ↻"
                        },
                        Action::ScanAntigravityPatches,
                        false,
                    );
                    let has_backup = self
                        .antigravity_patches
                        .as_ref()
                        .map_or(false, |r| r.has_backup);
                    if has_backup {
                        c.button(
                            w - 395.0,
                            220.0,
                            185.0,
                            "Восстановить оригинал",
                            Action::RestoreAntigravityPatches,
                            false,
                        );
                    }

                    let notice_y = 286.0;
                    c.rect(x + 24.0, notice_y, card_w - 48.0, 60.0, BG, 10.0);
                    c.fitted_text(
                        x + 40.0,
                        notice_y + 10.0,
                        card_w - 80.0,
                        if cfg!(target_os = "macos") {
                            "На macOS переподписывается весь пакет Antigravity"
                        } else {
                            "После смены режима VPN перезапустите Antigravity"
                        },
                        12.0,
                        WARNING,
                        true,
                    );
                    c.fitted_text(
                        x + 40.0,
                        notice_y + 32.0,
                        card_w - 80.0,
                        if cfg!(target_os = "macos") {
                            "Полный оригинал хранится вне .app; доступно восстановление."
                        } else {
                            "Так новые соединения приложения используют актуальный маршрут."
                        },
                        12.0,
                        MUTED,
                        false,
                    );

                    #[cfg(target_os = "macos")]
                    let comp_rows = [
                        (
                            multilink_core::antigravity_patch::ComponentKind::Desktop,
                            "Antigravity для macOS",
                            "Подпись всего .app · полная резервная копия",
                        ),
                        (
                            multilink_core::antigravity_patch::ComponentKind::Cli,
                            "Antigravity CLI для macOS",
                            "~/.gemini/bin/agy · только бинарник Mach-O",
                        ),
                    ];
                    #[cfg(not(target_os = "macos"))]
                    let comp_rows = [
                        (
                            multilink_core::antigravity_patch::ComponentKind::Desktop,
                            "Antigravity Desktop",
                            "language_server.exe",
                        ),
                        (
                            multilink_core::antigravity_patch::ComponentKind::Ide,
                            "Antigravity IDE",
                            "agy.exe / main.js / extension.js / language_server_windows_x64.exe",
                        ),
                        (
                            multilink_core::antigravity_patch::ComponentKind::Cli,
                            "Antigravity CLI",
                            "agy.exe (консольный агент)",
                        ),
                    ];

                    let mut cy = 362.0;
                    for (comp_type, comp_name, comp_files) in comp_rows {
                        let comp_info = self
                            .antigravity_patches
                            .as_ref()
                            .and_then(|r| r.components.iter().find(|c| c.kind == comp_type));
                        let state = comp_info
                            .map(|c| c.state)
                            .unwrap_or(multilink_core::antigravity_patch::PatchState::Unknown);

                        let (state_label, state_color, can_patch) = match state {
                            multilink_core::antigravity_patch::PatchState::Patched => {
                                ("✓ Патч обнаружен", ACCENT, false)
                            }
                            multilink_core::antigravity_patch::PatchState::NotPatched => {
                                ("⚠ Патч отсутствует", WARNING, true)
                            }
                            multilink_core::antigravity_patch::PatchState::Partial
                            | multilink_core::antigravity_patch::PatchState::Error => {
                                ("! Частичная модификация", DANGER, true)
                            }
                            multilink_core::antigravity_patch::PatchState::Unknown
                            | multilink_core::antigravity_patch::PatchState::NotInstalled => {
                                ("○ Не установлен", MUTED, false)
                            }
                        };

                        c.text(x + 28.0, cy + 5.0, "●", 14.0, state_color, false);
                        c.text(x + 48.0, cy + 4.0, comp_name, 15.0, TEXT, true);
                        c.fitted_text(
                            x + 48.0,
                            cy + 26.0,
                            card_w - 410.0,
                            comp_files,
                            11.0,
                            MUTED,
                            false,
                        );
                        c.fitted_text(
                            w - 370.0,
                            cy + 14.0,
                            152.0,
                            state_label,
                            12.0,
                            state_color,
                            true,
                        );

                        if can_patch {
                            let is_checked = self.antigravity_selected_patches.contains(&comp_type);
                            c.button(
                                w - 200.0,
                                cy + 5.0,
                                140.0,
                                if is_checked {
                                    "☑ Выбрано"
                                } else {
                                    "☐ Применить"
                                },
                                Action::TogglePatchComponent(comp_type),
                                is_checked,
                            );
                        }
                        cy += 55.0;
                        c.line(x + 24.0, cy, card_w - 48.0);
                        cy += 10.0;
                    }

                    let selected_count = self.antigravity_selected_patches.len();
                    c.text(
                        x + 28.0,
                        cy + 18.0,
                        &format!("Выбрано компонентов: {selected_count}"),
                        13.0,
                        TEXT,
                        true,
                    );
                    if let Some(status) = &self.antigravity_patch_status {
                        c.fitted_text(
                            x + 220.0,
                            cy + 18.0,
                            card_w - 470.0,
                            status,
                            12.0,
                            ACCENT,
                            false,
                        );
                    }
                    c.button(
                        w - 245.0,
                        cy + 8.0,
                        185.0,
                        "Применить выбранное",
                        Action::ApplyAntigravityPatches,
                        selected_count > 0 && !self.antigravity_patch_busy,
                    );
                    c.fitted_text(
                        x + 28.0,
                        cy + 58.0,
                        card_w - 56.0,
                        "Безопасность: Резервная копия создаётся автоматически. Системные переменные https_proxy не изменяются.",
                        11.0,
                        MUTED,
                        false,
                    );
                } else if !self.settings.rules.is_empty() && route_rows.is_empty() {
                    c.text(x + 24.0, 408.0, "Ничего не найдено", 20.0, TEXT, true);
                    c.text(
                        x + 24.0,
                        448.0,
                        "Попробуйте другой запрос или очистите поиск.",
                        13.0,
                        MUTED,
                        false,
                    );
                    c.button(
                        x + 24.0,
                        488.0,
                        180.0,
                        "Очистить поиск",
                        Action::ClearSearch,
                        false,
                    );
                } else if self.settings.rules.is_empty() {
                    c.text(x + 26.0, 408.0, "Пока без исключений", 20.0, TEXT, true);
                    c.text(
                        x + 26.0,
                        448.0,
                        "Добавьте example.com, 192.168.1.1 или 10.0.0.0/8.",
                        14.0,
                        MUTED,
                        false,
                    );
                    c.text(
                        x + 26.0,
                        480.0,
                        "Добавлять и удалять исключения можно без отключения VPN.",
                        13.0,
                        MUTED,
                        false,
                    );
                } else {
                    let delete_x = x + card_w - 64.0;
                    let edit_x = delete_x - 48.0;
                    let status_x = edit_x - 124.0;
                    let route_x = status_x - 148.0;
                    c.text(x + 24.0, 396.0, "ПРАВИЛО", 10.0, MUTED, true);
                    c.text(route_x, 396.0, "МАРШРУТ", 10.0, MUTED, true);
                    c.text(status_x, 396.0, "СОСТОЯНИЕ", 10.0, MUTED, true);
                    c.text(edit_x + 2.0, 396.0, "ДЕЙСТВИЯ", 10.0, MUTED, true);
                    c.line(x + 24.0, 422.0, card_w - 48.0);
                    for (row, (i, rule)) in route_rows
                        .into_iter()
                        .enumerate()
                        .skip(self.offset)
                        .take(((h - 538.0) / 60.0).max(1.0) as usize)
                    {
                        let y = 432.0 + (row - self.offset) as f64 * 60.0;
                        let parts: Vec<_> = rule.split(',').collect();
                        let key = multilink_core::rule_key(rule);
                        let disabled = self.settings.disabled_rules.contains(&key);
                        let row_rect = LogicalRect::from_xywh(x + 12.0, y, card_w - 24.0, 56.0);
                        let action = Action::RuleDetails(i);
                        if disabled || c.hover == Some(action) {
                            c.b.fill_rect(
                                row_rect,
                                if c.hover == Some(action) {
                                    LINE.with_opacity(0.5)
                                } else {
                                    BG.with_opacity(0.65)
                                },
                                10.0,
                            );
                        }
                        if !self.busy {
                            c.hits.push((row_rect, action));
                        }
                        let (kind, icon) = match parts.first().copied().unwrap_or("") {
                            "PROCESS-NAME" => ("Приложение", 12),
                            "PROCESS-PATH" | "PROCESS-PATH-WILDCARD" => ("Путь приложения", 12),
                            "RULE-SET" => ("Набор сайтов", 14),
                            "IP-CIDR" | "IP-CIDR6" => ("Подсеть", 14),
                            _ => ("Домен", 4),
                        };
                        c.rect(
                            x + 24.0,
                            y + 11.0,
                            34.0,
                            34.0,
                            if disabled {
                                LINE.with_opacity(0.45)
                            } else {
                                SOFT
                            },
                            9.0,
                        );
                        let native_icon = {
                            #[cfg(target_os = "macos")]
                            {
                                if let Some(pixels) = parts
                                    .get(1)
                                    .and_then(|value| app_badges.get(*value))
                                    .and_then(|badge| badge.icon.as_ref())
                                {
                                    c.b.image(
                                        LogicalRect::from_xywh(x + 24.0, y + 11.0, 34.0, 34.0),
                                        64,
                                        64,
                                        pixels.clone(),
                                    );
                                    if disabled {
                                        c.rect(
                                            x + 24.0,
                                            y + 11.0,
                                            34.0,
                                            34.0,
                                            PANEL.with_opacity(0.5),
                                            9.0,
                                        );
                                    }
                                    true
                                } else {
                                    false
                                }
                            }
                            #[cfg(not(target_os = "macos"))]
                            {
                                false
                            }
                        };
                        if !native_icon {
                            c.b.icon(
                                IconId(icon),
                                LogicalRect::from_xywh(x + 32.0, y + 19.0, 18.0, 18.0),
                                if disabled { MUTED } else { ACCENT },
                            );
                        }
                        let members = self
                            .settings
                            .rule_groups
                            .iter()
                            .find(|g| g.first() == Some(&key))
                            .map_or(1, Vec::len);
                        let value = parts.get(1).copied().unwrap_or_default();
                        #[cfg(target_os = "macos")]
                        let value = app_badges
                            .get(value)
                            .map(|badge| badge.name.as_str())
                            .unwrap_or(value);
                        let title = if value == "RU-SITES" {
                            i18n::tr(language, "Российские сайты").into_owned()
                        } else if members > 1 {
                            format!("{value}  +{}", members - 1)
                        } else {
                            value.to_owned()
                        };
                        let name_x = x + 72.0;
                        let name_w = (route_x - name_x - 20.0).max(1.0);
                        c.fitted_text(
                            name_x,
                            y + 7.0,
                            name_w,
                            &title,
                            14.0,
                            if disabled { MUTED } else { TEXT },
                            true,
                        );
                        let detail = self
                            .settings
                            .rule_notes
                            .get(&key)
                            .filter(|note| !note.is_empty())
                            .map(|note| note.replace(['\n', '\r', '\t'], " "))
                            .unwrap_or_else(|| i18n::tr(language, kind).into_owned());
                        c.fitted_text(name_x, y + 31.0, name_w, &detail, 11.0, MUTED, false);
                        let target = parts.get(2).copied().unwrap_or("DIRECT");
                        let target_label = match target {
                            "DIRECT" => i18n::tr(language, "Напрямую").into_owned(),
                            "MULTILINK" => i18n::tr(language, "Через VPN").into_owned(),
                            _ => {
                                let name = multilink_core::server_route_name(target).unwrap_or_else(|| {
                                    target.strip_prefix("COUNTRY-").unwrap_or(target).to_owned()
                                });
                                let chained = self.settings.nodes.iter().any(|n| {
                                    n.name == name && n.dialer_proxy.is_some()
                                });
                                if chained {
                                    format!("⇄ {name}")
                                } else {
                                    name
                                }
                            }
                        };
                        c.rect(
                            route_x,
                            y + 15.0,
                            136.0,
                            26.0,
                            if disabled {
                                LINE.with_opacity(0.4)
                            } else {
                                SOFT
                            },
                            8.0,
                        );
                        c.fitted_text(
                            route_x + 10.0,
                            y + 19.0,
                            116.0,
                            &target_label,
                            11.5,
                            if disabled { MUTED } else { ACCENT },
                            true,
                        );
                        c.badge_sized(
                            status_x,
                            y + 15.0,
                            if disabled {
                                "○ Выключено"
                            } else {
                                "● Включено"
                            },
                            !disabled,
                            112.0,
                        );
                        c.icon_button(edit_x, y + 8.0, 1, Action::EditRule(i), "Изменить правило");
                        c.icon_button(
                            delete_x,
                            y + 8.0,
                            2,
                            Action::DeleteRule(i),
                            "Удалить правило",
                        );
                    }
                }
            }
            Page::Statistics => {
                c.card(x, 128.0, width, 244.0);
                c.text(
                    x + 24.0,
                    151.0,
                    "Трафик с начала подключения",
                    18.0,
                    TEXT,
                    true,
                );
                c.text(x + 24.0, 185.0, "↓ Загрузка", 12.0, ACCENT, true);
                c.text(x + 135.0, 185.0, "↑ Отдача", 12.0, MUTED, false);
                for i in 0..4 {
                    c.line(x + 24.0, 230.0 + i as f64 * 39.0, width - 44.0);
                }
                if self.history.is_empty() {
                    c.text(
                        x + width / 2.0 - 119.0,
                        267.0,
                        "Ожидание подключения",
                        16.0,
                        MUTED,
                        false,
                    );
                } else {
                    let max = self
                        .history
                        .iter()
                        .map(|(d, u)| d.max(*u))
                        .fold(1024.0, f64::max);
                    let bar = (width - 44.0) / 90.0;
                    for (i, (d, u)) in self.history.iter().enumerate() {
                        let px = x + 24.0 + i as f64 * bar;
                        let dh = (d / max * 130.0).max(1.0);
                        let uh = (u / max * 130.0).max(1.0);
                        c.rect(px, 358.0 - dh, bar * 0.48, dh, ACCENT, 1.0);
                        c.rect(px + bar * 0.5, 358.0 - uh, bar * 0.35, uh, MUTED, 1.0);
                    }
                }
                let values = [
                    ("ПОЛУЧЕНО", bytes(self.metrics.download as f64)),
                    ("ОТПРАВЛЕНО", bytes(self.metrics.upload as f64)),
                    ("СОЕДИНЕНИЯ", self.metrics.connections.to_string()),
                ];
                let cw = (width - 28.0) / 3.0;
                for (i, (label, value)) in values.iter().enumerate() {
                    let cx = x + i as f64 * (cw + 14.0);
                    c.card(cx, 395.0, cw, 108.0);
                    c.text(cx + 20.0, 413.0, label, 11.0, MUTED, true);
                    c.text(cx + 20.0, 442.0, value, 28.0, TEXT, true);
                }
                c.text(x, 527.0, "Журнал событий", 18.0, TEXT, true);
                for (i, log) in self
                    .logs
                    .iter()
                    .take(((h - 620.0) / 30.0).max(1.0) as usize)
                    .enumerate()
                {
                    c.fitted_text(
                        x,
                        566.0 + i as f64 * 30.0,
                        width,
                        i18n::tr(language, log)
                            .lines()
                            .next()
                            .unwrap_or_default(),
                        12.0,
                        MUTED,
                        false,
                    );
                }
            }
            Page::Settings => {
                let page_start_hits = c.hits.len();
                let page_start_disabled = c.disabled_hits.len();
                let card_w = width;
                let scroll_y = self.offset as f64 * 35.0;
                let clip_top = 115.0;
                let clip_bottom = (h - 75.0).max(clip_top + 10.0);
                c.b.push_clip(LogicalRect::from_xywh(
                    0.0,
                    clip_top,
                    w,
                    clip_bottom - clip_top,
                ));

                // Card 1: Network Connection Modes
                let y1 = 128.0 - scroll_y;
                c.card(x, y1, card_w, 328.0);
                c.text(x + 24.0, y1 + 20.0, "Подключение", 17.0, TEXT, true);
                c.text(
                    x + 24.0,
                    y1 + 56.0,
                    if cfg!(target_os = "macos") {
                        "Системный прокси"
                    } else {
                        "Системный прокси"
                    },
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y1 + 78.0,
                    if cfg!(target_os = "macos") {
                        "Автоматически настраивать прокси браузеров и приложений."
                    } else if cfg!(target_os = "linux") {
                        "Автоматическая настройка прокси рабочего стола GNOME."
                    } else {
                        "Для браузеров и приложений с поддержкой прокси."
                    },
                    12.0,
                    MUTED,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    y1 + 52.0,
                    self.settings.system_proxy,
                    Action::ToggleSystemProxy,
                );
                c.line(x + 24.0, y1 + 104.0, card_w - 48.0);
                c.text(x + 24.0, y1 + 120.0, "TUN — весь трафик", 14.0, TEXT, true);
                c.text(
                    x + 24.0,
                    y1 + 142.0,
                    if cfg!(target_os = "macos") {
                        "Весь трафик Mac, включая DNS. macOS запросит доступ при подключении."
                    } else if cfg!(target_os = "linux") {
                        "Весь трафик Linux. Сетевые права ядра настраивает пакет DEB/RPM."
                    } else {
                        "Перехват сетевого стека (требуются права администратора)."
                    },
                    12.0,
                    MUTED,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    y1 + 116.0,
                    self.settings.tun,
                    Action::ToggleTun,
                );
                c.line(x + 24.0, y1 + 168.0, card_w - 48.0);
                c.text(
                    x + 24.0,
                    y1 + 184.0,
                    "Режим «Только правила»",
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y1 + 206.0,
                    "Обычный трафик напрямую, VPN — только для сайтов/игр из правил.",
                    12.0,
                    MUTED,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    y1 + 180.0,
                    self.settings.rules_only,
                    Action::ToggleRulesOnly,
                );
                c.line(x + 24.0, y1 + 232.0, card_w - 48.0);
                c.text(
                    x + 24.0,
                    y1 + 248.0,
                    "Изолировать локальный прокси",
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y1 + 270.0,
                    "Ограничить доступ сторонних приложений к SOCKS/HTTP и API.",
                    12.0,
                    MUTED,
                    false,
                );
                let (iso_active, iso_desc) =
                    multilink_mihomo::proxy_isolation_status(&self.settings, self.connected);
                c.text(
                    x + 24.0,
                    y1 + 294.0,
                    iso_desc,
                    10.5,
                    if iso_active {
                        ACCENT
                    } else if self.settings.isolate_local_proxy {
                        Color::rgba(241, 194, 92, 255)
                    } else {
                        MUTED
                    },
                    false,
                );
                c.button(
                    x + card_w - 188.0,
                    y1 + 252.0,
                    108.0,
                    "Подробнее",
                    Action::ShowProxyIsolationDetails,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    y1 + 248.0,
                    self.settings.isolate_local_proxy,
                    Action::ToggleIsolateLocalProxy,
                );

                // Card 2: Autostart & Autoconnect
                let y2 = 472.0 - scroll_y;
                c.card(x, y2, card_w, 168.0);
                c.text(x + 24.0, y2 + 20.0, "Запуск программы", 16.0, TEXT, true);
                c.text(
                    x + 24.0,
                    y2 + 52.0,
                    if cfg!(target_os = "macos") {
                        "Запускать при входе в macOS"
                    } else if cfg!(target_os = "linux") {
                        "Запускать при входе в систему"
                    } else {
                        "Запускать вместе с Windows"
                    },
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y2 + 74.0,
                    if cfg!(target_os = "macos") {
                        "Работать в фоне со значком в строке меню."
                    } else if cfg!(target_os = "linux") {
                        "Открывать окно при входе в систему. Закрытие окна завершает VPN."
                    } else {
                        "Приложение запускается в фоновом режиме в системном трее."
                    },
                    12.0,
                    MUTED,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    y2 + 50.0,
                    self.autostart,
                    Action::ToggleAutostart,
                );
                c.line(x + 24.0, y2 + 100.0, card_w - 48.0);
                c.text(
                    x + 24.0,
                    y2 + 116.0,
                    "Автоподключение при старте",
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y2 + 138.0,
                    "Автоматически включать VPN-соединение при запуске программы.",
                    12.0,
                    MUTED,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    y2 + 114.0,
                    self.settings.autoconnect,
                    Action::ToggleAutoconnect,
                );

                // Card 3: PIN Protection
                let y3 = 656.0 - scroll_y;
                c.card(x, y3, card_w, 86.0);
                let pin_active = self.settings.pin_code.is_some();
                c.text(
                    x + 24.0,
                    y3 + 22.0,
                    "Защита настроек PIN-кодом",
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y3 + 46.0,
                    if !pin_active {
                        "PIN не задан · изменение параметров доступно всем"
                    } else if self.pin_unlocked {
                        "Разблокировано · изменения параметров временно разрешены"
                    } else {
                        "Заблокировано · для любых изменений требуется ввести PIN"
                    },
                    12.0,
                    if pin_active { ACCENT } else { MUTED },
                    false,
                );
                if !pin_active {
                    c.button(
                        x + card_w - 144.0,
                        y3 + 23.0,
                        130.0,
                        "Задать PIN",
                        Action::OpenSetPin,
                        false,
                    );
                } else {
                    c.button(
                        x + card_w - 264.0,
                        y3 + 23.0,
                        82.0,
                        "Сменить",
                        Action::OpenSetPin,
                        false,
                    );
                    c.button(
                        x + card_w - 176.0,
                        y3 + 23.0,
                        72.0,
                        "Снять",
                        Action::RemovePin,
                        false,
                    );
                    c.button(
                        x + card_w - 98.0,
                        y3 + 23.0,
                        84.0,
                        if self.pin_unlocked {
                            "Заблокир."
                        } else {
                            "Открыть"
                        },
                        if self.pin_unlocked {
                            Action::LockPin
                        } else {
                            Action::OpenSetPin
                        },
                        false,
                    );
                }

                // Card 4: Server Selection Policy
                let y4 = 758.0 - scroll_y;
                c.card(x, y4, card_w, 86.0);
                c.text(
                    x + 24.0,
                    y4 + 22.0,
                    &format!("Выбор сервера: {}", self.settings.policy.label()),
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    y4 + 46.0,
                    policy_detail(self.settings.policy),
                    12.0,
                    MUTED,
                    false,
                );
                c.icon_button(
                    x + card_w - 52.0,
                    y4 + 23.0,
                    14,
                    Action::Policy,
                    "Сменить алгоритм выбора сервера",
                );

                // Card 5: App Updates (GitHub Releases)
                let y5 = 860.0 - scroll_y;
                c.card(x, y5, card_w, 86.0);
                c.text(
                    x + 24.0,
                    y5 + 22.0,
                    &format!("Версия приложения: v{}", env!("CARGO_PKG_VERSION")),
                    14.0,
                    TEXT,
                    true,
                );
                let update_sub = if self.checking_update {
                    "Проверка обновлений на GitHub…".to_string()
                } else if let Some(ver) = &self.update_available {
                    format!("Доступна новая версия {ver} на GitHub!")
                } else {
                    "У вас установлена последняя официальная версия.".to_string()
                };
                c.text(
                    x + 24.0,
                    y5 + 46.0,
                    &update_sub,
                    12.0,
                    if self.update_available.is_some() {
                        ACCENT
                    } else {
                        MUTED
                    },
                    false,
                );
                if let Some(ver) = &self.update_available {
                    c.button(
                        x + card_w - 150.0,
                        y5 + 23.0,
                        136.0,
                        &format!("Скачать {ver}"),
                        Action::OpenUpdateLink,
                        true,
                    );
                } else {
                    c.button(
                        x + card_w - 130.0,
                        y5 + 23.0,
                        116.0,
                        if self.checking_update {
                            "Проверка…"
                        } else {
                            "Проверить"
                        },
                        Action::CheckUpdate,
                        false,
                    );
                }

                // Card 6: Language
                let y6 = 962.0 - scroll_y;
                c.card(x, y6, card_w, 80.0);
                c.text(x + 24.0, y6 + 22.0, "Язык интерфейса:", 14.0, TEXT, true);
                c.text(
                    x + 162.0,
                    y6 + 22.0,
                    i18n::label(&self.settings.language),
                    14.0,
                    ACCENT,
                    true,
                );
                c.icon_button(
                    x + card_w - 52.0,
                    y6 + 13.0,
                    14,
                    Action::Language,
                    "Изменить язык",
                );

                // Card 7: Backup & Restore
                let y7 = 1058.0 - scroll_y;
                c.card(x, y7, card_w, 86.0);
                c.text(
                    x + 24.0,
                    y7 + 22.0,
                    "Резервная копия настроек",
                    14.0,
                    TEXT,
                    true,
                );
                c.fitted_text(
                    x + 24.0,
                    y7 + 46.0,
                    card_w - 280.0,
                    "Экспорт всех параметров, правил и PIN в файл или импорт из него.",
                    12.0,
                    MUTED,
                    false,
                );
                c.button(
                    x + card_w - 216.0,
                    y7 + 23.0,
                    98.0,
                    "Экспорт",
                    Action::ExportSettings,
                    false,
                );
                c.button(
                    x + card_w - 108.0,
                    y7 + 23.0,
                    98.0,
                    "Импорт",
                    Action::ImportSettings,
                    false,
                );

                // Bottom notes & actions
                let gateway_y = 1160.0 - scroll_y;
                c.card(x, gateway_y, card_w, 104.0);
                c.text(
                    x + 24.0,
                    gateway_y + 15.0,
                    "LAN-хост Everty",
                    16.0,
                    TEXT,
                    true,
                );
                c.text(
                    x + 24.0,
                    gateway_y + 46.0,
                    "Устройства с ключом используют правила этого клиента.",
                    12.0,
                    MUTED,
                    false,
                );
                c.toggle(
                    x + card_w - 68.0,
                    gateway_y + 14.0,
                    self.settings.lan_gateway.is_some(),
                    Action::ToggleLanGateway,
                );
                if self.settings.lan_gateway.is_some() {
                    c.button(
                        x + card_w - 226.0,
                        gateway_y + 14.0,
                        140.0,
                        "QR и ссылка",
                        Action::ShareLanGateway,
                        false,
                    );
                    c.button(
                        x + card_w - 226.0,
                        gateway_y + 53.0,
                        140.0,
                        "Копировать ключ",
                        Action::CopyLanGatewayKey,
                        false,
                    );
                }
                let y8 = 1280.0 - scroll_y;
                c.text(
                    x,
                    y8 + 8.0,
                    if self.connected {
                        "Перед изменением сетевого режима отключитесь от VPN."
                    } else if cfg!(target_os = "macos") {
                        "TUN защищает весь Mac. Системный прокси можно использовать отдельно."
                    } else {
                        "Режимы TUN и прокси можно включать вместе."
                    },
                    12.0,
                    MUTED,
                    false,
                );
                c.icon_button(
                    x + card_w - 42.0,
                    y8,
                    2,
                    Action::ClearServers,
                    "Очистить библиотеку серверов",
                );

                let _ = c.b.pop_clip();
                let mut i = page_start_hits;
                while i < c.hits.len() {
                    let (rect, _) = &c.hits[i];
                    if rect.bottom() <= clip_top || rect.top() >= clip_bottom {
                        c.hits.remove(i);
                    } else {
                        i += 1;
                    }
                }
                let mut j = page_start_disabled;
                while j < c.disabled_hits.len() {
                    let (rect, _) = &c.disabled_hits[j];
                    if rect.bottom() <= clip_top || rect.top() >= clip_bottom {
                        c.disabled_hits.remove(j);
                    } else {
                        j += 1;
                    }
                }
            }
        }
        c.line(x, h - 70.0, width);
        c.rect(
            x,
            h - 46.0,
            6.0,
            6.0,
            if self.connected { ACCENT } else { MUTED },
            3.0,
        );
        c.fitted_text(
            x + 17.0,
            h - 54.0,
            width - 34.0,
            &shortened(i18n::tr(language, &self.notice).as_ref(), 105),
            12.0,
            MUTED,
            false,
        );
        if let Some(bar) = self.scroll_bar {
            c.b.fill_rect(bar.track, LINE, 4.0);
            c.b.fill_rect(
                bar.thumb,
                if self.scroll_drag.is_some()
                    || bar.track.inset(Insets::all(-5.0)).contains(self.pointer)
                {
                    ACCENT
                } else {
                    MUTED.with_opacity(0.65)
                },
                4.0,
            );
        }
        if self.modal.is_none() {
            if c.tooltip.is_none() {
                if let Some((rect, hint)) = c
                    .disabled_hits
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(self.pointer))
                {
                    c.tooltip = Some((*rect, hint.clone()));
                }
            }
            c.paint_tooltip(w, h);
        }
        if let Some(ref modal) = self.modal {
            c.hits.clear();
            c.b.set_layer(PaintLayer::Overlay);
            c.rect(0.0, 0.0, w, h, Color::rgba(0, 0, 0, 180), 0.0);
            let mx = (w - 660.0) / 2.0;
            let modal_height = match modal {
                Modal::MacPatchConsent(_) => 400.0,
                Modal::BrokenRules(_) => 420.0,
                Modal::ProcessRule if cfg!(target_os = "macos") => 384.0,
                Modal::Rule | Modal::ProcessRule | Modal::RuRule => 360.0,
                Modal::ShareQr { .. } | Modal::LanSync { .. } => 420.0,
                Modal::ProxyIsolationDetails => 360.0,
                _ => 320.0,
            };
            let my = (h - modal_height) / 2.0;
            c.card(mx, my, 660.0, modal_height);
            if let Modal::BrokenRules(broken) = modal {
                let total = broken.len();
                c.text(
                    mx + 28.0,
                    my + 24.0,
                    "Обнаружены проблемные правила",
                    21.0,
                    WARNING,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 66.0,
                    &format!(
                        "Найдено несовместимых или повреждённых правил: {total}.\nИз-за них ядро не может запустить подключение."
                    ),
                    13.0,
                    TEXT,
                    false,
                );
                let mut y = my + 120.0;
                for item in broken.iter().take(4) {
                    c.text(
                        mx + 28.0,
                        y,
                        &format!("• {}", shortened(&item.rule, 68)),
                        12.0,
                        TEXT,
                        true,
                    );
                    c.text(
                        mx + 42.0,
                        y + 18.0,
                        &shortened(&item.reason, 72),
                        11.0,
                        MUTED,
                        false,
                    );
                    y += 44.0;
                }
                if total > 4 {
                    c.text(
                        mx + 28.0,
                        y,
                        &format!("… и ещё {} правил", total - 4),
                        12.0,
                        MUTED,
                        false,
                    );
                }
                c.button(mx + 28.0, my + 356.0, 110.0, "Отмена", Action::Close, false);
                c.button(
                    mx + 150.0,
                    my + 356.0,
                    165.0,
                    "К маршрутам",
                    Action::OpenRoutingFromModal,
                    false,
                );
                c.button(
                    mx + 327.0,
                    my + 356.0,
                    305.0,
                    "Отключить и подключиться",
                    Action::DisableBrokenRulesAndConnect,
                    true,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if let Modal::MacPatchConsent(restore) = modal {
                c.text(
                    mx + 28.0,
                    my + 24.0,
                    if *restore {
                        "Восстановить Antigravity?"
                    } else {
                        "Применить патч Antigravity?"
                    },
                    21.0,
                    TEXT,
                    true,
                );
                c.text(mx + 28.0, my + 78.0,
                    if *restore {
                        "Antigravity будет закрыт.\nВернётся весь исходный пакет вместе с подписью Google.\nПроекты и настройки пользователя не изменяются."
                    } else {
                        "Antigravity будет закрыт. Полная копия сохранится вне .app.\nИзменятся поле ineligible и подпись пакета приложения.\nЛокальная подпись заменит подпись Google.\nHardened Runtime и существующие разрешения сохраняются."
                    }, 13.0, WARNING, false);
                if !*restore {
                    c.toggle(
                        mx + 28.0,
                        my + 200.0,
                        self.mac_patch_allow_local_libraries,
                        Action::ToggleMacPatchLibraries,
                    );
                    c.text(
                        mx + 88.0,
                        my + 204.0,
                        "Разрешить локальную подпись Electron",
                        13.0,
                        TEXT,
                        true,
                    );
                    c.text(mx + 28.0, my + 246.0, "Опция ослабляет проверку Team ID библиотек этого Antigravity.\nНужна для Electron; Gatekeeper и SIP глобально не отключаются.", 12.0, MUTED, false);
                }
                c.button(
                    mx + 28.0,
                    my + 324.0,
                    296.0,
                    if *restore {
                        "Завершить и восстановить"
                    } else {
                        "Завершить и применить"
                    },
                    if *restore {
                        Action::RestoreAntigravityPatches
                    } else {
                        Action::ApplyAntigravityPatches
                    },
                    true,
                );
                c.button(
                    mx + 336.0,
                    my + 324.0,
                    296.0,
                    "Отмена",
                    Action::Close,
                    false,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if let Modal::RuleDetails(index) = modal {
                if let Some(rule) = self.settings.rules.get(*index) {
                    let key = multilink_core::rule_key(rule);
                    let disabled = self.settings.disabled_rules.contains(&key);
                    let parts: Vec<_> = rule.split(',').collect();
                    let target = parts.get(2).copied().unwrap_or("DIRECT");
                    let route = match target {
                        "DIRECT" => "Напрямую".to_owned(),
                        "MULTILINK" => "Через VPN".to_owned(),
                        _ => multilink_core::server_route_name(target)
                            .unwrap_or_else(|| target.to_owned()),
                    };
                    c.text(
                        mx + 28.0,
                        my + 24.0,
                        "Изменить состояние правила?",
                        21.0,
                        TEXT,
                        true,
                    );
                    c.raw_text(
                        mx + 28.0,
                        my + 76.0,
                        &shortened(parts.get(1).copied().unwrap_or(""), 60),
                        15.0,
                        TEXT,
                        true,
                    );
                    c.raw_text(
                        mx + 28.0,
                        my + 110.0,
                        &format!("Маршрут: {}", shortened(&route, 55)),
                        14.0,
                        ACCENT,
                        true,
                    );
                    c.text(mx + 28.0, my + 148.0, "Выключенное правило сохраняется, но не направляет трафик.\nПосле изменения новые соединения используют актуальные правила.\nVPN останется подключённым.", 13.0, MUTED, false);
                    c.button(
                        mx + 28.0,
                        my + 246.0,
                        296.0,
                        if disabled {
                            "Включить правило"
                        } else {
                            "Выключить правило"
                        },
                        Action::ToggleRule(*index),
                        true,
                    );
                    c.button(
                        mx + 336.0,
                        my + 246.0,
                        296.0,
                        "Отмена",
                        Action::Close,
                        false,
                    );
                }
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            } else if matches!(modal, Modal::ProxyIsolationDetails) {
                c.text(
                    mx + 28.0,
                    my + 24.0,
                    "Изоляция локального прокси",
                    21.0,
                    TEXT,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 54.0,
                    "Защита от утечек и обхода ограничений Split Tunneling",
                    12.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 86.0,
                    "1. Зачем это нужно?",
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 108.0,
                    "Приложения, исключённые из VPN (DIRECT), могут сканировать порт 127.0.0.1:17890\nили API управления, чтобы обойти маршрутизацию и узнать внешний IP VPN-сервера.",
                    12.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 152.0,
                    "2. Как работает изоляция?",
                    14.0,
                    TEXT,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 174.0,
                    "В режиме TUN отдельный порт 17890 полностью отключается (нет слушателя на сокете),\nа API управления защищается криптографическим токеном.",
                    12.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 218.0,
                    "3. Текущий статус защиты:",
                    14.0,
                    TEXT,
                    true,
                );
                let (iso_active, iso_desc) =
                    multilink_mihomo::proxy_isolation_status(&self.settings, self.connected);
                c.text(
                    mx + 28.0,
                    my + 242.0,
                    iso_desc,
                    13.0,
                    if iso_active {
                        ACCENT
                    } else if self.settings.isolate_local_proxy {
                        Color::rgba(241, 194, 92, 255)
                    } else {
                        MUTED
                    },
                    true,
                );
                c.button(
                    mx + 483.0,
                    my + 304.0,
                    149.0,
                    "Понятно",
                    Action::Close,
                    true,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if let Modal::ShareQr {
                title,
                content,
                caption,
            } = modal
            {
                c.text(mx + 28.0, my + 24.0, title, 21.0, TEXT, true);
                c.text(mx + 28.0, my + 54.0, caption, 12.0, MUTED, false);
                draw_qr(&mut c, mx + 28.0, my + 84.0, 240.0, content);
                c.text(
                    mx + 290.0,
                    my + 94.0,
                    "ССЫЛКА ДЛЯ ПОДКЛЮЧЕНИЯ:",
                    11.0,
                    MUTED,
                    true,
                );
                c.card(mx + 290.0, my + 115.0, 342.0, 110.0);
                c.b.push_clip(LogicalRect::from_xywh(mx + 300.0, my + 125.0, 322.0, 90.0));
                c.raw_text(
                    mx + 300.0,
                    my + 125.0,
                    &shortened(content, 180),
                    12.0,
                    TEXT,
                    false,
                );
                let _ = c.b.pop_clip();
                c.button(
                    mx + 290.0,
                    my + 245.0,
                    342.0,
                    "📋 Скопировать ссылку",
                    Action::CopyQrContent,
                    true,
                );
                c.button(
                    mx + 483.0,
                    my + 360.0,
                    149.0,
                    "Закрыть",
                    Action::Close,
                    false,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if let Modal::LanSync { url, pin } = modal {
                c.text(
                    mx + 28.0,
                    my + 24.0,
                    "Принять по QR / Wi-Fi",
                    21.0,
                    TEXT,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 54.0,
                    "Отсканируйте камерой смартфона или перейдите в браузере:",
                    12.0,
                    MUTED,
                    false,
                );
                draw_qr(&mut c, mx + 28.0, my + 84.0, 240.0, url);
                c.text(
                    mx + 290.0,
                    my + 94.0,
                    "КОД ПОДТВЕРЖДЕНИЯ (PIN):",
                    11.0,
                    MUTED,
                    true,
                );
                c.rect(mx + 290.0, my + 114.0, 150.0, 42.0, SOFT, 8.0);
                c.text(mx + 316.0, my + 122.0, pin, 24.0, ACCENT, true);
                c.text(
                    mx + 290.0,
                    my + 175.0,
                    "АДРЕС ВЕБ-ИНТЕРФЕЙСА:",
                    11.0,
                    MUTED,
                    true,
                );
                c.text(mx + 290.0, my + 195.0, url, 13.0, TEXT, false);
                c.button(
                    mx + 290.0,
                    my + 230.0,
                    240.0,
                    "Скопировать адрес",
                    Action::CopyQrContent,
                    false,
                );
                c.text(
                    mx + 290.0,
                    my + 295.0,
                    "Ожидание отправки со смартфона или браузера…",
                    12.0,
                    MUTED,
                    false,
                );
                c.button(
                    mx + 483.0,
                    my + 360.0,
                    149.0,
                    "Закрыть",
                    Action::Close,
                    true,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if let Modal::ServerChain(node_idx) = modal {
                let modal_w = 700.0;
                let modal_h = 520.0;
                let sx = (w - modal_w) / 2.0;
                let sy = (h - modal_h) / 2.0;
                c.card(sx, sy, modal_w, modal_h);

                let target_node = self.settings.nodes.get(*node_idx);
                let target_name = target_node.map(|n| n.name.as_str()).unwrap_or("Сервер");
                let relay_name = target_node.and_then(|n| n.dialer_proxy.as_deref());
                let relay_node = relay_name
                    .and_then(|r| self.settings.nodes.iter().find(|n| n.name == r));

                c.text(
                    sx + 24.0,
                    sy + 18.0,
                    &format!("Двойной туннель: {}", shortened(target_name, 30)),
                    18.0,
                    TEXT,
                    true,
                );
                let sub = if self.connected {
                    "Изменения применяются сразу без отключения VPN"
                } else {
                    "Выберите промежуточный сервер (вход → выход → интернет)"
                };
                c.text(sx + 24.0, sy + 44.0, sub, 12.0, if self.connected { ACCENT } else { MUTED }, false);
                c.button(
                    sx + modal_w - 116.0,
                    sy + 16.0,
                    92.0,
                    "Назад",
                    Action::CloseServerChain(*node_idx),
                    false,
                );

                // Visual route diagram card
                let dy = sy + 72.0;
                let dw = modal_w - 48.0;
                let dh = 112.0;
                c.card(sx + 24.0, dy, dw, dh);

                let node_status = |n: Option<&multilink_core::Node>| -> (Color, String) {
                    match n {
                        Some(node) if node.delay.is_some() => {
                            let d = node.delay.unwrap();
                            let col = if d < 250 { ACCENT } else { WARNING };
                            (col, format!("{d} ms"))
                        }
                        Some(node)
                            if self.connected && node.quality.history.last() == Some(&0) =>
                        {
                            (DANGER, "недоступен".into())
                        }
                        Some(node) if node.quality.latency_ms > 0.0 => {
                            (MUTED, format!("~{:.0} ms", node.quality.latency_ms))
                        }
                        Some(_) => (MUTED, "не проверялся".into()),
                        None => (DANGER, "не найден".into()),
                    }
                };
                let (target_col, target_ping) = node_status(target_node);
                let (relay_col, relay_ping) = if relay_name.is_some() {
                    node_status(relay_node)
                } else {
                    (MUTED, String::new())
                };

                let box_y = dy + 22.0;
                let box_h = 54.0;
                let draw_hop = |c: &mut Canvas<'_>, bx: f64, bw: f64, top: &str, bottom: &str, border: Color, active_dot: bool| {
                    let r = LogicalRect::from_xywh(bx, box_y, bw, box_h);
                    c.b.fill_rect(r, Color::rgba(20, 27, 36, 255), 8.0);
                    c.b.stroke_rect(r, border, 1.5, 8.0);
                    c.b.push_clip(r);
                    if active_dot {
                        c.rect(bx + 10.0, box_y + 13.0, 7.0, 7.0, border, 3.5);
                        c.text(bx + 22.0, box_y + 7.0, top, 12.0, TEXT, true);
                    } else {
                        c.text(bx + 12.0, box_y + 7.0, top, 12.0, TEXT, true);
                    }
                    c.text(bx + 12.0, box_y + 29.0, bottom, 11.0, border, true);
                    let _ = c.b.pop_clip();
                };
                let draw_arrow = |c: &mut Canvas<'_>, x1: f64, x2: f64, col: Color| {
                    let my = box_y + box_h / 2.0;
                    c.rect(x1, my - 1.5, (x2 - x1 - 6.0).max(4.0), 3.0, col, 1.5);
                    c.text(x2 - 12.0, my - 9.0, "▸", 14.0, col, true);
                };

                let left_x = sx + 40.0;
                let dev_w = 104.0;
                let net_w = 96.0;
                let net_x = sx + 24.0 + dw - 16.0 - net_w;
                draw_hop(&mut c, left_x, dev_w, "Устройство", "клиент", ACCENT, true);
                if let Some(rn) = relay_name {
                    let r_w = 166.0;
                    let t_w = 166.0;
                    let r_x = left_x + dev_w + 30.0;
                    let t_x = r_x + r_w + 30.0;
                    draw_arrow(&mut c, left_x + dev_w + 4.0, r_x - 2.0, relay_col);
                    draw_hop(
                        &mut c,
                        r_x,
                        r_w,
                        &shortened(rn, 16),
                        &format!("вход · {relay_ping}"),
                        relay_col,
                        true,
                    );
                    draw_arrow(&mut c, r_x + r_w + 4.0, t_x - 2.0, target_col);
                    draw_hop(
                        &mut c,
                        t_x,
                        t_w,
                        &shortened(target_name, 16),
                        &format!("выход · {target_ping}"),
                        target_col,
                        true,
                    );
                    draw_arrow(&mut c, t_x + t_w + 4.0, net_x - 2.0, target_col);
                } else {
                    let t_w = 216.0;
                    let t_x = left_x + dev_w + (net_x - (left_x + dev_w) - t_w) / 2.0;
                    draw_arrow(&mut c, left_x + dev_w + 4.0, t_x - 2.0, target_col);
                    draw_hop(
                        &mut c,
                        t_x,
                        t_w,
                        &shortened(target_name, 22),
                        &format!("напрямую · {target_ping}"),
                        target_col,
                        true,
                    );
                    draw_arrow(&mut c, t_x + t_w + 4.0, net_x - 2.0, target_col);
                }
                let net_col = if target_node.and_then(|n| n.delay).is_some() {
                    ACCENT
                } else if self.connected
                    && target_node.is_some_and(|n| n.quality.history.last() == Some(&0))
                {
                    DANGER
                } else {
                    MUTED
                };
                draw_hop(&mut c, net_x, net_w, "Интернет", "выход IP", net_col, true);

                let verdict = match (relay_name, target_node.and_then(|n| n.delay), relay_node.and_then(|n| n.delay)) {
                    (Some(_), Some(td), _) => (format!("● Цепочка работает · общий пинг {td} ms"), ACCENT),
                    (Some(rn), None, None)
                        if self.connected
                            && relay_node.is_some_and(|n| n.quality.history.last() == Some(&0)) =>
                    {
                        (format!("✕ Промежуточный сервер «{}» не отвечает", shortened(rn, 22)), DANGER)
                    }
                    (Some(_), None, _)
                        if self.connected
                            && target_node.is_some_and(|n| n.quality.history.last() == Some(&0)) =>
                    {
                        let detail = self
                            .last_ping_error
                            .as_deref()
                            .map(|e| format!(" ({})", shortened(e, 48)))
                            .unwrap_or_default();
                        (format!("✕ Цепочка не отвечает{detail}"), DANGER)
                    }
                    (Some(_), None, _) => {
                        ("○ Нажмите «⚡ Проверить», чтобы измерить реальную задержку цепочки".into(), MUTED)
                    }
                    (None, Some(td), _) => (format!("● Прямое подключение работает · {td} ms"), ACCENT),
                    (None, None, _)
                        if self.connected
                            && target_node.is_some_and(|n| n.quality.history.last() == Some(&0)) =>
                    {
                        let detail = self
                            .last_ping_error
                            .as_deref()
                            .map(|e| format!(" ({})", shortened(e, 42)))
                            .unwrap_or_default();
                        (format!("✕ Напрямую не отвечает{detail} — попробуйте цепочку ниже"), WARNING)
                    }
                    (None, None, _) => ("○ Прямое подключение (без промежуточного сервера)".into(), MUTED),
                };
                c.text(sx + 40.0, dy + 86.0, &verdict.0, 12.0, verdict.1, true);

                // Action bar for chain modal
                let ay = sy + 196.0;
                c.button(
                    sx + 24.0,
                    ay,
                    148.0,
                    "Напрямую (сброс)",
                    Action::SetServerRelay(*node_idx, None),
                    relay_name.is_none(),
                );
                c.button(
                    sx + 182.0,
                    ay,
                    136.0,
                    "⚡ Проверить",
                    Action::PingServer(*node_idx),
                    false,
                );

                // Build candidate relay list sorted by availability
                let mut candidates: Vec<(usize, &multilink_core::Node)> = self
                    .settings
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(i, n)| {
                        *i != *node_idx
                            && n.enabled
                            && multilink_core::validate_dialer_proxy_chain(
                                &self.settings.nodes,
                                target_name,
                                &n.name,
                            )
                            .is_ok()
                    })
                    .collect();
                candidates.sort_by_key(|(_, n)| {
                    let avail = if n.delay.is_some() {
                        0
                    } else if self.connected && n.quality.history.last() == Some(&0) {
                        3
                    } else if n.quality.latency_ms > 0.0 {
                        1
                    } else {
                        2
                    };
                    let sort_ms = n
                        .delay
                        .unwrap_or_else(|| {
                            if n.quality.latency_ms > 0.0 {
                                n.quality.latency_ms as u64
                            } else {
                                u64::MAX
                            }
                        });
                    (avail, sort_ms)
                });
                let alive_count = candidates.iter().filter(|(_, n)| n.delay.is_some()).count();

                let per_page = 12usize;
                let pages = candidates.len().div_ceil(per_page).max(1);
                let page = self.chain_page.min(pages - 1);
                if pages > 1 {
                    c.text(
                        sx + modal_w - 224.0,
                        ay + 10.0,
                        &format!("{} / {}", page + 1, pages),
                        12.0,
                        MUTED,
                        false,
                    );
                    if page > 0 {
                        c.button(sx + modal_w - 168.0, ay, 64.0, "←", Action::ChainPage(page - 1), false);
                    }
                    if page + 1 < pages {
                        c.button(sx + modal_w - 94.0, ay, 64.0, "→", Action::ChainPage(page + 1), false);
                    }
                }

                // 2-column relay picker list
                let list_y = sy + 244.0;
                c.card(sx + 24.0, list_y, modal_w - 48.0, 250.0);
                c.text(
                    sx + 40.0,
                    list_y + 12.0,
                    "ВЫБЕРИТЕ ПРОМЕЖУТОЧНЫЙ СЕРВЕР (ДОСТУПНЫЕ ПЕРВЫМИ)",
                    10.0,
                    MUTED,
                    true,
                );
                let count_label = format!("ДОСТУПНО: {alive_count} / {}", candidates.len());
                c.text(
                    sx + modal_w - 170.0,
                    list_y + 12.0,
                    &count_label,
                    10.0,
                    if alive_count > 0 { ACCENT } else { MUTED },
                    true,
                );
                if candidates.is_empty() {
                    c.text(
                        sx + 40.0,
                        list_y + 60.0,
                        "Нет других включённых серверов для построения цепочки.",
                        13.0,
                        MUTED,
                        false,
                    );
                } else {
                    for (local, (cand_idx, node)) in candidates
                        .iter()
                        .skip(page * per_page)
                        .take(per_page)
                        .enumerate()
                    {
                        let col = local / 6;
                        let row = local % 6;
                        let rx = sx + 36.0 + col as f64 * 318.0;
                        let ry = list_y + 34.0 + row as f64 * 34.0;
                        let rect = LogicalRect::from_xywh(rx, ry, 308.0, 30.0);
                        let selected = relay_name == Some(node.name.as_str());
                        let action = Action::SetServerRelay(*node_idx, Some(*cand_idx));
                        let is_live = node.delay.is_some();
                        if selected || c.hover == Some(action) {
                            c.b.fill_rect(
                                rect,
                                if selected {
                                    SOFT
                                } else {
                                    Color::rgba(29, 39, 51, 255)
                                },
                                6.0,
                            );
                        } else if is_live {
                            c.b.fill_rect(rect, Color::rgba(20, 38, 34, 255), 6.0);
                        }
                        if selected {
                            c.b.stroke_rect(rect, ACCENT, 1.5, 6.0);
                        } else if let Some(d) = node.delay {
                            let tint = if d < 250 {
                                Color::rgba(111, 230, 180, 75)
                            } else {
                                Color::rgba(240, 180, 0, 75)
                            };
                            c.b.stroke_rect(rect, tint, 1.0, 6.0);
                        }
                        let (dot_col, ping_text, ping_col) = if let Some(d) = node.delay {
                            let col = if d < 250 { ACCENT } else { WARNING };
                            (col, format!("{d} ms"), col)
                        } else if self.connected && node.quality.history.last() == Some(&0) {
                            (DANGER, "✕".into(), DANGER)
                        } else if node.quality.latency_ms > 0.0 {
                            (MUTED, format!("~{:.0}", node.quality.latency_ms), MUTED)
                        } else {
                            (MUTED, "—".into(), MUTED)
                        };
                        c.rect(rx + 10.0, ry + 11.5, 7.0, 7.0, dot_col, 3.5);
                        let name_color = if selected {
                            ACCENT
                        } else if self.connected && node.delay.is_none() && node.quality.history.last() == Some(&0) {
                            MUTED
                        } else {
                            TEXT
                        };
                        c.text(rx + 24.0, ry + 6.0, &shortened(&node.name, 26), 12.5, name_color, selected);
                        let sw = if ping_text.len() > 2 { 52.0 } else { 18.0 };
                        c.text(rx + 308.0 - sw, ry + 7.0, &ping_text, 11.0, ping_col, true);
                        c.hits.push((rect, action));
                    }
                }

                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if let Modal::ServerDiagnostics(node_idx) = modal {
                let modal_w = 720.0;
                let modal_h = 560.0;
                let sx = (w - modal_w) / 2.0;
                let sy = (h - modal_h) / 2.0;
                c.card(sx, sy, modal_w, modal_h);
                let node_name = self
                    .settings
                    .nodes
                    .get(*node_idx)
                    .map(|n| n.name.as_str())
                    .unwrap_or("Сервер");
                c.text(
                    sx + 24.0,
                    sy + 18.0,
                    &format!("Диагностика сервера: {}", shortened(node_name, 35)),
                    19.0,
                    TEXT,
                    true,
                );
                c.text(
                    sx + 24.0,
                    sy + 44.0,
                    "Глубокая проверка TLS, задержек и доступности ключевых сервисов",
                    12.0,
                    MUTED,
                    false,
                );

                if let Some(node) = self.settings.nodes.get(*node_idx) {
                    let host = node
                        .proxy
                        .get("server")
                        .and_then(|v| v.as_str())
                        .unwrap_or("—");
                    let port = node
                        .proxy
                        .get("port")
                        .and_then(|v| v.as_u64())
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "—".into());
                    let ping_str = node
                        .delay
                        .map(|d| format!("{d} ms"))
                        .unwrap_or_else(|| "—".into());
                    let jitter_str = format!("{:.1} ms", node.quality.jitter_ms);
                    let rel_str = format!("{:.0}%", node.quality.reliability * 100.0);
                    let samples_str = format!("{}", node.quality.samples);

                    c.rect(sx + 20.0, sy + 66.0, modal_w - 40.0, 48.0, BG, 8.0);
                    c.b.stroke_rect(
                        LogicalRect::from_xywh(sx + 20.0, sy + 66.0, modal_w - 40.0, 48.0),
                        LINE,
                        1.0,
                        8.0,
                    );

                    c.text(
                        sx + 32.0,
                        sy + 74.0,
                        &format!("Узел: {host}:{port}"),
                        11.0,
                        MUTED,
                        false,
                    );
                    c.text(
                        sx + 32.0,
                        sy + 90.0,
                        &format!("Пинг: {ping_str} · Jitter: {jitter_str}"),
                        12.0,
                        ACCENT,
                        true,
                    );

                    c.text(
                        sx + 250.0,
                        sy + 74.0,
                        "Стабильность канала",
                        11.0,
                        MUTED,
                        false,
                    );
                    c.text(
                        sx + 250.0,
                        sy + 90.0,
                        &format!("{rel_str} ({samples_str} проверок)"),
                        12.0,
                        TEXT,
                        true,
                    );

                    c.text(
                        sx + 440.0,
                        sy + 74.0,
                        "История доступности",
                        11.0,
                        MUTED,
                        false,
                    );
                    c.draw_availability_bars(sx + 440.0, sy + 88.0, node, true);

                    let has_chain = node.dialer_proxy.is_some();
                    c.button(
                        sx + modal_w - 224.0,
                        sy + 73.0,
                        108.0,
                        if has_chain { "⇄ Цепочка ●" } else { "⇄ Цепочка" },
                        Action::OpenServerChain(*node_idx),
                        has_chain,
                    );
                    c.button(
                        sx + modal_w - 108.0,
                        sy + 73.0,
                        88.0,
                        "⚡ Пинг",
                        Action::PingServer(*node_idx),
                        false,
                    );
                }

                // Presets row
                let current_preset = self.diagnostics_preset;
                let presets = [
                    (
                        multilink_mihomo::server_diagnostics::EndpointPreset::All,
                        "Все (8)",
                        85.0,
                    ),
                    (
                        multilink_mihomo::server_diagnostics::EndpointPreset::Antigravity,
                        "Antigravity (5)",
                        130.0,
                    ),
                    (
                        multilink_mihomo::server_diagnostics::EndpointPreset::GoogleApi,
                        "Google API (6)",
                        130.0,
                    ),
                    (
                        multilink_mihomo::server_diagnostics::EndpointPreset::General,
                        "Общий Web (2)",
                        125.0,
                    ),
                ];
                let mut bx = sx + 20.0;
                for (preset, label, btn_w) in presets {
                    let is_active = current_preset == preset;
                    c.button(
                        bx,
                        sy + 122.0,
                        btn_w,
                        label,
                        Action::SetDiagnosticsPreset(preset),
                        is_active,
                    );
                    bx += btn_w + 10.0;
                }

                // Table Header
                let ty = sy + 162.0;
                c.card(sx + 20.0, ty, modal_w - 40.0, 330.0);
                c.text(sx + 35.0, ty + 12.0, "СЕРВИС / ЭНДПОИНТ", 10.0, MUTED, true);
                c.text(sx + 300.0, ty + 12.0, "МЕТОД", 10.0, MUTED, true);
                c.text(sx + 370.0, ty + 12.0, "HTTP", 10.0, MUTED, true);
                c.text(sx + 440.0, ty + 12.0, "RTT", 10.0, MUTED, true);
                c.text(sx + 530.0, ty + 12.0, "СТАТУС", 10.0, MUTED, true);
                c.line(sx + 25.0, ty + 30.0, modal_w - 50.0);

                if self.diagnostics_checking {
                    c.text(
                        sx + 220.0,
                        ty + 140.0,
                        "Проверка узла (TCP / TLS Handshake)…",
                        14.0,
                        ACCENT,
                        true,
                    );
                } else if let Some(report) = &self.server_diagnostics {
                    for (idx, ep) in report.endpoints.iter().take(6).enumerate() {
                        let ey = ty + 36.0 + idx as f64 * 46.0;
                        c.text(sx + 35.0, ey + 4.0, ep.name.as_str(), 13.0, TEXT, true);
                        c.text(
                            sx + 35.0,
                            ey + 22.0,
                            &shortened(&ep.url, 38),
                            10.0,
                            MUTED,
                            false,
                        );
                        c.text(sx + 300.0, ey + 12.0, ep.method.as_str(), 11.0, MUTED, true);
                        let code_str = ep
                            .status_code
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "—".into());
                        c.text(sx + 370.0, ey + 12.0, &code_str, 12.0, TEXT, true);
                        c.text(
                            sx + 440.0,
                            ey + 12.0,
                            &format!("{} ms", ep.latency_ms),
                            12.0,
                            ACCENT,
                            false,
                        );

                        let (badge_text, badge_color) = match ep.status {
                            multilink_mihomo::server_diagnostics::EndpointStatus::Ok => {
                                ("● Доступен", ACCENT)
                            }
                            multilink_mihomo::server_diagnostics::EndpointStatus::Limited => {
                                ("▲ Ограничен", WARNING)
                            }
                            multilink_mihomo::server_diagnostics::EndpointStatus::Failed => {
                                ("✕ Ошибка", DANGER)
                            }
                        };
                        c.text(sx + 530.0, ey + 12.0, badge_text, 12.0, badge_color, true);
                    }
                } else {
                    c.text(
                        sx + 240.0,
                        ty + 140.0,
                        "Нажмите «Повторить» для запуска",
                        13.0,
                        MUTED,
                        false,
                    );
                }

                // Bottom summary and buttons
                let bottom_y = sy + modal_h - 52.0;
                if let Some(rep) = &self.server_diagnostics {
                    let exit_text = if let Some(ip) = &rep.exit_ip {
                        format!("Внешний IP: {ip} · {}", shortened(&rep.summary, 45))
                    } else {
                        shortened(&rep.summary, 60).to_string()
                    };
                    c.text(sx + 24.0, bottom_y + 12.0, &exit_text, 11.0, MUTED, false);
                }
                c.button(
                    sx + modal_w - 290.0,
                    bottom_y,
                    140.0,
                    "Повторить ↻",
                    Action::RunServerDiagnostics(*node_idx),
                    false,
                );
                c.button(
                    sx + modal_w - 140.0,
                    bottom_y,
                    116.0,
                    "Закрыть",
                    Action::CloseServerDiagnostics,
                    true,
                );

                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if *modal == Modal::AntigravityServersCheck {
                let modal_w = 680.0;
                let modal_h = 530.0;
                let sx = (w - modal_w) / 2.0;
                let sy = (h - modal_h) / 2.0;

                c.rect(sx, sy, modal_w, modal_h, PANEL, 12.0);
                c.b.stroke_rect(
                    LogicalRect::from_xywh(sx, sy, modal_w, modal_h),
                    LINE,
                    1.0,
                    12.0,
                );

                c.text(
                    sx + 24.0,
                    sy + 20.0,
                    "Проверка серверов для Antigravity",
                    21.0,
                    TEXT,
                    true,
                );
                c.text(
                    sx + 24.0,
                    sy + 46.0,
                    "Доступность Google API (HTTP 400/404) и региональный статус узлов",
                    12.0,
                    MUTED,
                    false,
                );

                // Restart Tip Box
                let tip_y = sy + 72.0;
                c.rect(sx + 20.0, tip_y, modal_w - 40.0, 56.0, BG, 8.0);
                c.b.stroke_rect(
                    LogicalRect::from_xywh(sx + 20.0, tip_y, modal_w - 40.0, 56.0),
                    WARNING.with_opacity(0.35),
                    1.0,
                    8.0,
                );
                c.text(
                    sx + 32.0,
                    tip_y + 8.0,
                    "💡 Важно: Перезапуск Antigravity при смене состояния VPN",
                    12.0,
                    WARNING,
                    true,
                );
                c.text(
                    sx + 32.0,
                    tip_y + 24.0,
                    "После включения и отключения VPN приложение Antigravity нужно перезапустить.",
                    11.0,
                    TEXT,
                    false,
                );
                c.text(
                    sx + 32.0,
                    tip_y + 38.0,
                    "Ошибка «Agent execution terminated due to error (Error ID: ...)» = запрос пошёл мимо VPN.",
                    10.0,
                    MUTED,
                    false,
                );

                // Action Bar
                let act_y = tip_y + 68.0;
                c.button(
                    sx + 20.0,
                    act_y,
                    165.0,
                    if self.antigravity_checking_all {
                        "Тестирование… ⟳"
                    } else {
                        "Запустить тест ↻"
                    },
                    Action::RunAntigravityServersCheck,
                    self.antigravity_checking_all,
                );
                c.button(
                    sx + 195.0,
                    act_y,
                    225.0,
                    if self.antigravity_auto_select {
                        "☑ Автовыбор (HTTP 400)"
                    } else {
                        "☐ Автовыбор сервера"
                    },
                    Action::ToggleAntigravityAutoSelect,
                    self.antigravity_auto_select,
                );

                let mut effective = self.settings.clone();
                multilink_core::exclude_expired_access(&mut effective);
                let eligible: Vec<(usize, &multilink_core::Node)> = effective
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| n.enabled)
                    .collect();

                let page_size = 5;
                let total_pages = (eligible.len() + page_size - 1) / page_size;
                let current_page = self
                    .antigravity_check_page
                    .min(total_pages.saturating_sub(1));

                if total_pages > 1 {
                    c.text(
                        sx + modal_w - 200.0,
                        act_y + 12.0,
                        &format!("Стр. {} / {}", current_page + 1, total_pages),
                        12.0,
                        MUTED,
                        false,
                    );
                    if current_page > 0 {
                        c.button(
                            sx + modal_w - 110.0,
                            act_y,
                            38.0,
                            "←",
                            Action::AntigravityCheckPage(current_page - 1),
                            false,
                        );
                    }
                    if current_page + 1 < total_pages {
                        c.button(
                            sx + modal_w - 62.0,
                            act_y,
                            38.0,
                            "→",
                            Action::AntigravityCheckPage(current_page + 1),
                            false,
                        );
                    }
                }

                // Table Header
                let th_y = act_y + 46.0;
                c.text(sx + 30.0, th_y, "СЕРВЕР", 10.0, MUTED, true);
                c.text(sx + 230.0, th_y, "СТАТУС GOOGLE API", 10.0, MUTED, true);
                c.text(sx + modal_w - 235.0, th_y, "ТЕСТ", 10.0, MUTED, true);
                c.text(sx + modal_w - 130.0, th_y, "МАРШРУТ", 10.0, MUTED, true);
                c.line(sx + 20.0, th_y + 16.0, modal_w - 40.0);

                // Rows
                let start_idx = current_page * page_size;
                for (row_i, (node_idx, node)) in
                    eligible.iter().skip(start_idx).take(page_size).enumerate()
                {
                    let ry = th_y + 24.0 + row_i as f64 * 46.0;
                    c.line(sx + 20.0, ry + 40.0, modal_w - 40.0);

                    // Row hit target for right-click single check
                    let row_rect = LogicalRect::from_xywh(sx + 20.0, ry, modal_w - 245.0, 42.0);
                    c.hits
                        .push((row_rect, Action::SelectAntigravityServer(*node_idx)));

                    c.text(
                        sx + 30.0,
                        ry + 12.0,
                        &shortened(&node.name, 22),
                        14.0,
                        TEXT,
                        true,
                    );

                    let status = self.antigravity_servers_status.get(&node.name);
                    match status {
                        Some(Ok(multilink_mihomo::AntigravityCheck::Responded(code))) => {
                            c.text(sx + 230.0, ry + 12.0, "✓ Доступен", 13.0, ACCENT, true);
                            c.text(
                                sx + 320.0,
                                ry + 13.0,
                                &format!("HTTP {code}"),
                                11.0,
                                MUTED,
                                false,
                            );
                        }
                        Some(Ok(multilink_mihomo::AntigravityCheck::Blocked(code))) => {
                            c.text(sx + 230.0, ry + 12.0, "✗ Заблокирован", 13.0, DANGER, true);
                            c.text(
                                sx + 340.0,
                                ry + 13.0,
                                &format!("HTTP {code}"),
                                11.0,
                                MUTED,
                                false,
                            );
                        }
                        Some(Ok(multilink_mihomo::AntigravityCheck::Inconclusive(code))) => {
                            c.text(sx + 230.0, ry + 12.0, "✗ Не отвечает", 13.0, DANGER, true);
                            c.text(
                                sx + 330.0,
                                ry + 13.0,
                                &format!("HTTP {code}"),
                                11.0,
                                MUTED,
                                false,
                            );
                        }
                        Some(Err(e)) => {
                            c.text(sx + 230.0, ry + 12.0, "✗ Ошибка", 13.0, DANGER, true);
                            c.text(sx + 305.0, ry + 13.0, &shortened(e, 16), 10.0, MUTED, false);
                        }
                        None => {
                            if self.antigravity_checking_all {
                                c.text(sx + 230.0, ry + 12.0, "⟳ В очереди…", 12.0, WARNING, false);
                            } else {
                                c.text(
                                    sx + 230.0,
                                    ry + 12.0,
                                    "— Не проверялся",
                                    12.0,
                                    MUTED,
                                    false,
                                );
                            }
                        }
                    }

                    // Single test button
                    c.button(
                        sx + modal_w - 235.0,
                        ry + 4.0,
                        88.0,
                        "↻ Тест",
                        Action::CheckSingleAntigravityServer(*node_idx),
                        false,
                    );

                    let target_id = multilink_core::server_route_target(&node.name);
                    let is_selected = rule_targets
                        .get(self.rule_target)
                        .map_or(false, |(id, _)| id == &target_id);

                    if is_selected {
                        c.button(
                            sx + modal_w - 140.0,
                            ry + 4.0,
                            116.0,
                            "✓ Выбран",
                            Action::SelectAntigravityServer(*node_idx),
                            true,
                        );
                    } else {
                        c.button(
                            sx + modal_w - 140.0,
                            ry + 4.0,
                            116.0,
                            "Выбрать",
                            Action::SelectAntigravityServer(*node_idx),
                            false,
                        );
                    }
                }

                if eligible.is_empty() {
                    c.text(
                        sx + 30.0,
                        th_y + 40.0,
                        "В библиотеке нет включённых серверов",
                        14.0,
                        MUTED,
                        false,
                    );
                }

                // Bottom Buttons
                let bottom_y = sy + modal_h - 48.0;
                c.button(
                    sx + modal_w - 140.0,
                    bottom_y,
                    116.0,
                    "Закрыть",
                    Action::CloseAntigravityServersCheck,
                    false,
                );

                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if *modal == Modal::Language {
                c.text(mx + 28.0, my + 24.0, "Язык интерфейса", 23.0, TEXT, true);
                c.text(
                    mx + 28.0,
                    my + 61.0,
                    "Выберите язык. Изменение применяется сразу.",
                    13.0,
                    MUTED,
                    false,
                );
                for (index, (key, label)) in i18n::OPTIONS.iter().enumerate() {
                    c.button(
                        mx + 28.0 + (index % 2) as f64 * 312.0,
                        my + 98.0 + (index / 2) as f64 * 50.0,
                        292.0,
                        label,
                        Action::SelectLanguage(index),
                        self.settings.language == *key,
                    );
                }
                c.button(
                    mx + 483.0,
                    my + 264.0,
                    149.0,
                    "Готово",
                    Action::Close,
                    false,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if matches!(modal, Modal::SubscriptionDelete | Modal::ClearLibrary) {
                c.text(
                    mx + 28.0,
                    my + 24.0,
                    if *modal == Modal::ClearLibrary {
                        "Очистить библиотеку?"
                    } else {
                        "Удалить подписку?"
                    },
                    23.0,
                    TEXT,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 80.0,
                    &shortened(self.edit.text(), 65),
                    15.0,
                    TEXT,
                    true,
                );
                c.text(
                    mx + 28.0,
                    my + 122.0,
                    if *modal == Modal::ClearLibrary {
                        "Будут удалены все локальные серверы, подписки и сохранённый доступ."
                    } else {
                        "Будут удалены только серверы, принадлежащие одной этой подписке."
                    },
                    13.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 154.0,
                    if *modal == Modal::ClearLibrary {
                        "Восстановить доступ можно обновлением ссылки или новым ключом."
                    } else {
                        "Общие и вручную добавленные серверы останутся."
                    },
                    13.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 186.0,
                    "Привязки маршрутов сохранятся с временным переходом на VPN-пул.",
                    12.0,
                    MUTED,
                    false,
                );
                c.button(
                    mx + 355.0,
                    my + 264.0,
                    115.0,
                    "Отмена",
                    Action::Close,
                    false,
                );
                c.button(
                    mx + 483.0,
                    my + 264.0,
                    149.0,
                    "Удалить",
                    Action::Submit,
                    true,
                );
                self.input_rect = None;
                self.hits = c.hits;
                return c.b.finish();
            }
            if *modal == Modal::RouteImport {
                let count = self
                    .imported_routing
                    .as_ref()
                    .map(|v| v.rules.len())
                    .unwrap_or(0);
                let skipped = self.imported_routing_skipped.len();
                c.text(mx + 28.0, my + 24.0, "Импорт маршрутов", 23.0, TEXT, true);
                c.text(
                    mx + 28.0,
                    my + 80.0,
                    &if skipped > 0 {
                        format!(
                            "В файле: {count} совместимых правил (отфильтровано несовместимых: {skipped})."
                        )
                    } else {
                        format!("В файле: {count} правил. Будут импортированы заметки и политика.")
                    },
                    13.0,
                    if skipped > 0 { WARNING } else { TEXT },
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 118.0,
                    "Добавить: совпадающие правила будут обновлены.",
                    13.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 148.0,
                    "Заменить всё: текущий список маршрутов будет заменён.",
                    13.0,
                    MUTED,
                    false,
                );
                c.text(
                    mx + 28.0,
                    my + 190.0,
                    &shortened(i18n::tr(language, &self.notice).as_ref(), 76),
                    11.0,
                    MUTED,
                    false,
                );
                c.button(mx + 28.0, my + 264.0, 115.0, "Отмена", Action::Close, false);
                c.button(
                    mx + 285.0,
                    my + 264.0,
                    160.0,
                    "Заменить всё",
                    Action::ReplaceRoutes,
                    false,
                );
                c.button(
                    mx + 465.0,
                    my + 264.0,
                    167.0,
                    "Добавить",
                    Action::Submit,
                    true,
                );
                self.hits = c.hits;
                return c.b.finish();
            }
            let note = *modal == Modal::Note;
            let pin_auth = *modal == Modal::PinAuth;
            let set_pin = *modal == Modal::SetPin;
            let is_pin = pin_auth || set_pin;
            let subscription = matches!(
                modal,
                Modal::SubscriptionName | Modal::SubscriptionUrl | Modal::AccessCode
            );
            let import = *modal == Modal::Import || note || subscription || is_pin;
            let ru = *modal == Modal::RuRule;
            let process = *modal == Modal::ProcessRule;
            let route_fields = matches!(modal, Modal::Rule | Modal::ProcessRule);
            let antigravity = route_fields && self.antigravity_template;
            c.text(
                mx + 28.0,
                my + 23.0,
                if note {
                    "Заметка к правилу"
                } else if pin_auth {
                    "Ввод PIN-кода"
                } else if set_pin {
                    if self.settings.pin_code.is_some() {
                        "Смена PIN-кода"
                    } else {
                        "Установка PIN-кода"
                    }
                } else if *modal == Modal::AccessCode {
                    "Активация доступа"
                } else if *modal == Modal::SubscriptionName {
                    "Название подписки"
                } else if *modal == Modal::SubscriptionUrl {
                    "Изменить ссылку подписки"
                } else if import {
                    "Добавить подписку или серверы"
                } else if antigravity {
                    "Маршрут для Antigravity"
                } else if self.editing_rule.is_some() {
                    "Изменить правило"
                } else if ru {
                    "Российские сайты"
                } else if process {
                    "Маршрут для приложения"
                } else {
                    "Новое правило"
                },
                23.0,
                TEXT,
                true,
            );
            if route_fields {
                c.button(
                    mx + 28.0,
                    my + 68.0,
                    155.0,
                    "Домены и IP",
                    Action::RuleField(false),
                    !process,
                );
                c.button(
                    mx + 195.0,
                    my + 68.0,
                    155.0,
                    "Приложения",
                    Action::RuleField(true),
                    process,
                );
                c.text(
                    mx + 367.0,
                    my + 81.0,
                    "Один маршрут для всех значений",
                    12.0,
                    MUTED,
                    false,
                );
            } else {
                c.text(
                    mx + 28.0,
                    my + 68.0,
                    if note {
                        "Короткая заметка: назначение правила, приложение или пояснение."
                    } else if pin_auth {
                        "Введите PIN-код для доступа к управлению настройками и маршрутами."
                    } else if set_pin {
                        "Задайте PIN-код (от 4 символов) для блокировки изменений."
                    } else if *modal == Modal::AccessCode {
                        "Ключ из 6 символов. Например: AB7K9X. Регистр букв не важен."
                    } else if *modal == Modal::SubscriptionName {
                        "Удобное название для списка. До 80 символов."
                    } else if *modal == Modal::SubscriptionUrl {
                        "Новая ссылка применится после успешной загрузки и проверки серверов."
                    } else if import {
                        "Вставьте HTTPS-ссылку, Everty JSON, VLESS URI, Base64 или YAML."
                    } else if ru {
                        if self.editing_rule.is_some() {
                            "Маршрут для локального набора российских сайтов."
                        } else {
                            "Зоны .ru, .рф и локальный набор российских сервисов."
                        }
                    } else {
                        "Домены, ссылки или IP через запятую или точку с запятой."
                    },
                    13.0,
                    MUTED,
                    false,
                );
            }
            let process_extra = if process && cfg!(target_os = "macos") {
                16.0
            } else {
                0.0
            };
            #[cfg(target_os = "macos")]
            let selected_app = if process {
                app_badges.get(self.edit.text().trim())
            } else {
                None
            };
            #[cfg(target_os = "macos")]
            let bundle_selected = selected_app.is_some();
            #[cfg(not(target_os = "macos"))]
            let bundle_selected = false;
            let field = LogicalRect::from_xywh(
                mx + 28.0,
                my + if route_fields { 116.0 } else { 111.0 },
                604.0,
                49.0,
            );
            self.input_rect = if ru { None } else { Some(field) };
            if ru {
                c.b.fill_rect(field, BG, 8.0);
                c.b.stroke_rect(field, LINE, 1.0, 8.0);
                c.text(
                    field.left() + 14.0,
                    field.top() + 14.0,
                    "Российские сайты и домены",
                    14.0,
                    TEXT,
                    true,
                );
            } else if bundle_selected {
                #[cfg(target_os = "macos")]
                if let Some(badge) = selected_app {
                    c.rect(field.left(), field.top(), 604.0, 65.0, BG, 10.0);
                    c.b.stroke_rect(
                        LogicalRect::from_xywh(field.left(), field.top(), 604.0, 65.0),
                        LINE,
                        1.0,
                        10.0,
                    );
                    if let Some(pixels) = &badge.icon {
                        c.b.image(
                            LogicalRect::from_xywh(
                                field.left() + 14.0,
                                field.top() + 12.0,
                                42.0,
                                42.0,
                            ),
                            64,
                            64,
                            pixels.clone(),
                        );
                    } else {
                        c.b.icon(
                            IconId(12),
                            LogicalRect::from_xywh(
                                field.left() + 20.0,
                                field.top() + 19.0,
                                28.0,
                                28.0,
                            ),
                            ACCENT,
                        );
                    }
                    c.fitted_text(
                        field.left() + 72.0,
                        field.top() + 11.0,
                        420.0,
                        &badge.name,
                        16.0,
                        TEXT,
                        true,
                    );
                    c.text(
                        field.left() + 72.0,
                        field.top() + 38.0,
                        "Приложение и встроенные помощники",
                        12.0,
                        MUTED,
                        false,
                    );
                    c.text(
                        field.left() + 510.0,
                        field.top() + 24.0,
                        "Изменить",
                        12.0,
                        ACCENT,
                        true,
                    );
                    if !self.busy {
                        c.hits.push((
                            LogicalRect::from_xywh(field.left(), field.top(), 604.0, 65.0),
                            Action::ChooseApplication,
                        ));
                    }
                    self.input_rect = None;
                }
            } else {
                self.input_view.paint(
                    &self.edit,
                    &mut self.edit_scroll,
                    field,
                    self.field_focused && !self.busy,
                    self.caret_on,
                    field.contains(self.pointer),
                    if note {
                        "Например: основной и вспомогательный процессы приложения"
                    } else if pin_auth {
                        "PIN-код"
                    } else if set_pin {
                        "Новый PIN-код"
                    } else if *modal == Modal::AccessCode {
                        "AB7K9X"
                    } else if *modal == Modal::SubscriptionName {
                        "Например: Основная подписка"
                    } else if import {
                        "https://provider.example/subscription/…"
                    } else if process && cfg!(target_os = "macos") {
                        "Например: Safari или Google Chrome Helper"
                    } else if process && cfg!(target_os = "linux") {
                        "firefox или /usr/bin/firefox"
                    } else if process {
                        "program.exe"
                    } else {
                        "example.com или 192.168.0.0/16"
                    },
                    &mut c,
                );
            }
            if process && cfg!(target_os = "macos") && !bundle_selected {
                c.text(
                    mx + 28.0,
                    my + 168.0,
                    "Или выберите программу из папки «Программы».",
                    11.0,
                    MUTED,
                    false,
                );
            }
            if !ru {
                c.button(
                    mx + 28.0,
                    my + 177.0 + process_extra,
                    if process && cfg!(target_os = "macos") {
                        224.0
                    } else {
                        142.0
                    },
                    if process && cfg!(target_os = "macos") {
                        "Выбрать приложение…"
                    } else {
                        "Вставить"
                    },
                    if process && cfg!(target_os = "macos") {
                        Action::ChooseApplication
                    } else {
                        Action::Paste
                    },
                    false,
                );
            }
            if process && cfg!(target_os = "macos") {
                c.button(
                    mx + 264.0,
                    my + 177.0 + process_extra,
                    132.0,
                    "Вручную",
                    Action::ManualProcess,
                    false,
                );
            }
            if *modal == Modal::Import {
                c.button(
                    mx + 410.0,
                    my + 177.0 + process_extra,
                    222.0,
                    "Открыть файл…",
                    Action::ImportNodeFile,
                    false,
                );
            }
            if !import {
                let (target_id, target_name) = rule_targets
                    .get(self.rule_target)
                    .map(|(id, name)| (id.as_str(), name.as_str()))
                    .unwrap_or(("", "Напрямую"));
                let is_failed = self.antigravity_failed_nodes.contains(target_id);
                let display_label = if is_failed {
                    format!("⚠ {}", shortened(target_name, 15))
                } else {
                    shortened(target_name, 18).to_string()
                };
                c.button(
                    mx + 410.0,
                    my + 177.0 + process_extra,
                    222.0,
                    &format!("Маршрут: {display_label} →"),
                    Action::RuleTarget,
                    false,
                );
            }
            if !(process && cfg!(target_os = "macos")) {
                c.text(
                    mx + if ru { 28.0 } else { 190.0 },
                    my + 188.0 + process_extra,
                    if ru {
                        "Локальный набор MetaCubeX"
                    } else if cfg!(target_os = "macos") {
                        "⌘V · ⌘A · Enter · Esc"
                    } else {
                        "Ctrl+V · Ctrl+A · Enter · Esc"
                    },
                    12.0,
                    MUTED,
                    false,
                );
            }
            if !import {
                c.text(
                    mx + 190.0,
                    my + 241.0 + process_extra,
                    &shortened(&self.note_draft.replace(['\n', '\r', '\t'], " "), 48),
                    11.0,
                    MUTED,
                    false,
                );
                c.button(
                    mx + 28.0,
                    my + 229.0 + process_extra,
                    142.0,
                    "Заметка…",
                    Action::RuleNote,
                    false,
                );
                if antigravity {
                    c.button(
                        mx + 180.0,
                        my + 229.0 + process_extra,
                        220.0,
                        if self.antigravity_auto_select {
                            "☑ Автовыбор (HTTP 400)"
                        } else {
                            "☐ Автовыбор сервера"
                        },
                        Action::ToggleAntigravityAutoSelect,
                        self.antigravity_auto_select,
                    );
                    c.button(
                        mx + 410.0,
                        my + 229.0 + process_extra,
                        222.0,
                        "Проверить регион ☰",
                        Action::OpenAntigravityServersCheck,
                        false,
                    );
                }
            }
            if let Some((_, message)) = self.antigravity_result.as_ref().filter(|(id, _)| {
                antigravity
                    && rule_targets
                        .get(self.rule_target)
                        .is_some_and(|(target, _)| id == target)
            }) {
                let is_fail = message.contains("заблокирован")
                    || message.contains("не дала ответа")
                    || message.contains("Ошибка")
                    || message.contains("оборвался");
                c.text(
                    mx + 28.0,
                    my + 258.0,
                    &shortened(i18n::tr(language, message).as_ref(), 90),
                    12.0,
                    if is_fail { DANGER } else { ACCENT },
                    false,
                );
            }
            c.text(
                mx + 28.0,
                my + if import { 229.0 } else { 279.0 + process_extra },
                &shortened(
                    i18n::tr(language, &self.notice).as_ref(),
                    if antigravity { 99 } else { 76 },
                ),
                11.0,
                MUTED,
                false,
            );
            c.button(
                mx + 355.0,
                my + modal_height - 56.0,
                115.0,
                "Отмена",
                Action::Close,
                false,
            );
            c.button(
                mx + 483.0,
                my + modal_height - 56.0,
                149.0,
                if self.busy {
                    "Проверка…"
                } else if pin_auth {
                    "Подтвердить"
                } else if set_pin {
                    "Сохранить"
                } else if note {
                    "Готово"
                } else if *modal == Modal::AccessCode {
                    "Активировать"
                } else if subscription {
                    "Сохранить"
                } else if import {
                    "Импортировать"
                } else if self.editing_rule.is_some() {
                    "Сохранить"
                } else {
                    "Добавить"
                },
                Action::Submit,
                true,
            );
            if self.selecting_target && !import {
                c.hits.clear();
                c.card(mx, my, 660.0, modal_height.max(360.0));
                c.text(mx + 25.0, my + 16.0, "Выберите маршрут", 20.0, TEXT, true);
                c.text(
                    mx + 25.0,
                    my + 48.0,
                    "● доступен  ·  ○ не проверялся  ·  ✕ недоступен",
                    12.0,
                    MUTED,
                    false,
                );
                let pages = rule_targets.len().div_ceil(18).max(1);
                let page = self.target_page.min(pages - 1);
                c.text(
                    mx + 300.0,
                    my + 24.0,
                    &format!("{} / {}", page + 1, pages),
                    12.0,
                    MUTED,
                    false,
                );
                if page > 0 {
                    c.button(
                        mx + 357.0,
                        my + 15.0,
                        64.0,
                        "←",
                        Action::TargetPage(page - 1),
                        false,
                    );
                }
                if page + 1 < pages {
                    c.button(
                        mx + 432.0,
                        my + 15.0,
                        64.0,
                        "→",
                        Action::TargetPage(page + 1),
                        false,
                    );
                }
                for (i, (id, label)) in rule_targets.iter().enumerate().skip(page * 18).take(18) {
                    let local = i - page * 18;
                    let col = local / 9;
                    let row = local % 9;
                    let rx = mx + 20.0 + col as f64 * 310.0;
                    let ry = my + 70.0 + row as f64 * 27.0;
                    let action = Action::SelectRuleTarget(i);
                    let rect = LogicalRect::from_xywh(rx, ry, 302.0, 25.0);
                    let selected = i == self.rule_target;
                    if selected || c.hover == Some(action) {
                        c.b.fill_rect(
                            rect,
                            if selected {
                                SOFT
                            } else {
                                Color::rgba(29, 39, 51, 255)
                            },
                            5.0,
                        );
                    }
                    let matched_node = self
                        .settings
                        .nodes
                        .iter()
                        .find(|n| multilink_core::server_route_target(&n.name) == *id);
                    let (dot_color, status_text, status_color, text_color) =
                        if let Some(node) = matched_node {
                            if let Some(delay) = node.delay {
                                let color = if delay < 250 { ACCENT } else { WARNING };
                                (Some(color), Some(format!("{delay} ms")), color, if selected { ACCENT } else { TEXT })
                            } else if self.connected && node.quality.history.last() == Some(&0) {
                                (Some(DANGER), Some("✕".into()), DANGER, if selected { ACCENT } else { MUTED })
                            } else if node.quality.latency_ms > 0.0 {
                                (Some(MUTED), Some(format!("~{:.0}", node.quality.latency_ms)), MUTED, if selected { ACCENT } else { TEXT })
                            } else {
                                (Some(MUTED), Some("—".into()), MUTED, if selected { ACCENT } else { TEXT })
                            }
                        } else {
                            (None, None, MUTED, if selected { ACCENT } else { TEXT })
                        };
                    let base_value = if label.starts_with("Регион ") {
                        label.clone()
                    } else if let Some(code) = id.strip_prefix("COUNTRY-") {
                        format!("{code}  ·  {label}")
                    } else {
                        label.clone()
                    };
                    let value = if matched_node.is_some_and(|n| n.dialer_proxy.is_some()) {
                        format!("⇄ {base_value}")
                    } else {
                        base_value
                    };
                    c.b.push_clip(rect);
                    let text_x = if let Some(color) = dot_color {
                        c.rect(rx + 9.0, ry + 9.0, 7.0, 7.0, color, 3.5);
                        rx + 22.0
                    } else {
                        rx + 10.0
                    };
                    let max_chars = if status_text.is_some() { 26 } else { 35 };
                    c.text(
                        text_x,
                        ry + 3.0,
                        &shortened(&value, max_chars),
                        13.0,
                        text_color,
                        selected,
                    );
                    if let Some(st) = status_text {
                        let sw = if st.len() > 2 { 52.0 } else { 18.0 };
                        c.text(rx + 302.0 - sw, ry + 4.0, &st, 11.0, status_color, true);
                    }
                    let _ = c.b.pop_clip();
                    c.hits.push((rect, action));
                }
                c.button(
                    mx + 516.0,
                    my + 15.0,
                    115.0,
                    "Назад",
                    Action::RuleTarget,
                    false,
                );
            }
        }
        self.hits = c.hits;
        self.disabled_hits = c.disabled_hits;
        c.b.finish()
    }
}
fn policy_detail(policy: multilink_core::Policy) -> &'static str {
    match policy {
        multilink_core::Policy::Balance => "Распределяет подключения между доступными серверами.",
        multilink_core::Policy::Latency => "Выбирает сервер с наименьшей задержкой.",
        multilink_core::Policy::Stable => "Использует первый доступный сервер и резерв при сбое.",
        multilink_core::Policy::Smart => {
            "Сравнивает доступность и скорость, отдельно для правил сайтов."
        }
    }
}
fn search_field(
    c: &mut Canvas<'_>,
    edit: &TextEdit,
    view: &mut InputView,
    scroll: &mut f64,
    focused: bool,
    caret: bool,
    rect: LogicalRect,
    placeholder: &str,
    found: usize,
    total: usize,
) -> LogicalRect {
    c.b.fill_rect(rect, PANEL, 12.0);
    c.b.stroke_rect(
        rect,
        if focused {
            ACCENT.with_opacity(0.8)
        } else {
            LINE
        },
        1.0,
        12.0,
    );
    c.b.icon(
        IconId(22),
        LogicalRect::from_xywh(rect.left() + 14.0, rect.top() + 12.0, 20.0, 20.0),
        if focused { ACCENT } else { MUTED },
    );
    c.hits.push((rect, Action::FocusSearch));
    let trailing = if edit.text().is_empty() { 76.0 } else { 154.0 };
    let input = LogicalRect::from_xywh(
        rect.left() + 32.0,
        rect.top() + 1.0,
        rect.size.width.0 - 32.0 - trailing,
        42.0,
    );
    view.paint(
        edit,
        scroll,
        input,
        focused,
        caret,
        c.hover == Some(Action::FocusSearch),
        placeholder,
        c,
    );
    if edit.text().is_empty() {
        c.text(
            rect.right() - 57.0,
            rect.top() + 14.0,
            if cfg!(target_os = "macos") {
                "⌘ F"
            } else {
                "Ctrl F"
            },
            11.0,
            MUTED,
            false,
        );
    } else {
        c.fitted_text(
            rect.right() - 143.0,
            rect.top() + 14.0,
            88.0,
            &format!("{found} / {total}"),
            11.0,
            MUTED,
            true,
        );
        c.icon_button(
            rect.right() - 44.0,
            rect.top() + 2.0,
            23,
            Action::ClearSearch,
            "Очистить поиск",
        );
    }
    input
}

fn server_list(
    c: &mut Canvas<'_>,
    settings: &Settings,
    connected: bool,
    offset: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    query: &str,
) {
    c.card(x, y, w, h);
    if !settings.nodes.is_empty()
        && !settings
            .nodes
            .iter()
            .any(|n| search::node_matches(n, query))
    {
        c.text(x + 24.0, y + 28.0, "Ничего не найдено", 20.0, TEXT, true);
        c.text(
            x + 24.0,
            y + 66.0,
            "Попробуйте другой запрос или очистите поиск.",
            13.0,
            MUTED,
            false,
        );
        c.button(
            x + 24.0,
            y + 106.0,
            180.0,
            "Очистить поиск",
            Action::ClearSearch,
            false,
        );
        return;
    }
    if settings.nodes.is_empty() {
        c.rect(x + 24.0, y + 24.0, 42.0, 42.0, SOFT, 11.0);
        c.text(x + 38.0, y + 28.0, "+", 26.0, ACCENT, false);
        c.text(
            x + 82.0,
            y + 24.0,
            "Начните с вашей подписки",
            19.0,
            TEXT,
            true,
        );
        c.text(
            x + 82.0,
            y + 57.0,
            "Добавьте VLESS-серверы — остальное возьмёт на себя ядро.",
            13.0,
            MUTED,
            false,
        );
        c.button(
            x + 24.0,
            y + (h - 64.0).clamp(86.0, 112.0),
            206.0,
            "+ Добавить подписку",
            Action::Import,
            true,
        );
        return;
    }
    let col_qr = x + w - 64.0;
    let col_diag = col_qr - 48.0;
    let col_badge = col_diag - 112.0;
    let col_delay = col_badge - 85.0;

    c.text(x + 24.0, y + 14.0, "СЕРВЕР", 10.0, MUTED, true);
    c.text(col_delay, y + 14.0, "ЗАДЕРЖКА", 10.0, MUTED, true);
    c.text(col_badge, y + 14.0, "СОСТОЯНИЕ", 10.0, MUTED, true);
    c.text(col_diag + 6.0, y + 14.0, "ТЕСТ", 10.0, MUTED, true);
    c.text(col_qr + 9.0, y + 14.0, "QR", 10.0, MUTED, true);
    c.line(x + 18.0, y + 42.0, w - 36.0);
    let mut order: Vec<_> = settings
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| search::node_matches(node, query))
        .collect();
    order.sort_by_key(|(_, node)| {
        let availability = if node.delay.is_some() {
            0
        } else if node.quality.samples > 0 {
            2
        } else {
            1
        };
        (
            availability,
            if settings.rank_servers {
                std::cmp::Reverse(node.quality.score().unwrap_or(0))
            } else {
                std::cmp::Reverse(0)
            },
        )
    });
    for (position, (i, node)) in order
        .into_iter()
        .enumerate()
        .skip(offset)
        .take(((h - 47.0) / 59.0).max(1.0) as usize)
    {
        let ry = y + 48.0 + (position - offset) as f64 * 59.0;
        let row = LogicalRect::from_xywh(x + 10.0, ry, w - 20.0, 55.0);
        if !c.busy && c.hover == Some(Action::Toggle(i)) {
            c.b.fill_rect(
                row,
                if c.pressed == Some(Action::Toggle(i)) {
                    SOFT
                } else {
                    Color::rgba(30, 40, 48, 255)
                },
                7.0,
            );
        }
        c.rect(
            x + 20.0,
            ry + 9.0,
            34.0,
            34.0,
            if node.enabled { SOFT } else { BG },
            9.0,
        );
        c.text(
            x + 29.0,
            ry + 15.0,
            if node.enabled { "↗" } else { "—" },
            17.0,
            if node.enabled { ACCENT } else { MUTED },
            false,
        );
        let name_clip_w = (col_delay - (x + 68.0) - 12.0).max(10.0);
        c.b.push_clip(LogicalRect::from_xywh(x + 68.0, ry, name_clip_w, 55.0));
        c.fitted_text(
            x + 68.0,
            ry + 6.0,
            name_clip_w - 52.0,
            &node.name,
            14.0,
            TEXT,
            true,
        );
        c.draw_availability_bars(col_delay - 52.0, ry + 6.0, node, connected);
        let is_ru = multilink_core::is_russian_node(node);
        let quality_text = if is_ru {
            if let Some(desc) = node.description.as_deref().filter(|s| !s.is_empty()) {
                format!("🇷🇺 {desc}")
            } else {
                "🇷🇺 Локальный RU-узел (прямой доступ / вне пула умного режима)".to_string()
            }
        } else {
            let quality = node.quality.score().map(|score| {
                format!(
                    "{}{} / 100 · {} проверок",
                    if node.quality.samples < 3 { "≈" } else { "" },
                    score,
                    node.quality.samples
                )
            });
            match (node.description.as_deref().filter(|s| !s.is_empty()), quality) {
                (Some(desc), Some(q)) => format!("{desc} · {q}"),
                (Some(desc), None) => desc.to_owned(),
                (None, Some(q)) => q,
                (None, None) => "Оценка появится после проверок подключения".into(),
            }
        };
        let quality_text = if let Some(relay) = node.dialer_proxy.as_deref() {
            format!("⇄ {relay} · {quality_text}")
        } else {
            quality_text
        };
        c.text(
            x + 68.0,
            ry + 29.0,
            &quality_text,
            11.0,
            if is_ru { ACCENT } else { MUTED },
            false,
        );
        let _ = c.b.pop_clip();
        c.text(
            col_delay,
            ry + 18.0,
            &if connected {
                node.delay.map(|d| format!("{d} ms")).unwrap_or("—".into())
            } else {
                "—".into()
            },
            14.0,
            if node.delay.is_some() { ACCENT } else { MUTED },
            true,
        );
        let (badge_text, badge_active, badge_w) = if !node.enabled {
            ("Исключён", false, 84.0)
        } else if connected && node.delay.is_some() {
            ("● Доступен", true, 96.0)
        } else {
            ("○ Ожидание", false, 96.0)
        };
        c.badge_sized(col_badge, ry + 14.0, badge_text, badge_active, badge_w);
        if !c.busy {
            c.hits.push((row, Action::Toggle(i)));
        }
        c.icon_button(
            col_diag,
            ry + 8.5,
            12,
            Action::OpenServerDiagnostics(i),
            "Расширенная диагностика сервера",
        );
        c.icon_button(
            col_qr,
            ry + 8.5,
            21,
            Action::ShareNode(i),
            "Поделиться узлом (QR)",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filtered_actions_retain_original_indices_and_queries_are_separate() {
        let mut app = App::new(None);
        app.compact = false;
        app.page = Page::Servers;
        app.settings.nodes = multilink_core::parse_subscription("vless://00000000-0000-4000-8000-000000000001@one.invalid:443#One\nvless://00000000-0000-4000-8000-000000000002@two.invalid:443#Two").unwrap();
        app.search_edits[0].set_text("TWO");
        app.offset = 999;
        app.paint(1040.0, 740.0);
        assert_eq!(app.offset, 0);
        assert!(app.hits.iter().any(|(_, a)| *a == Action::Toggle(1)));
        assert!(!app.hits.iter().any(|(_, a)| *a == Action::Toggle(0)));
        app.settings.rules = vec![
            "DOMAIN-SUFFIX,one.invalid,DIRECT".into(),
            "DOMAIN-SUFFIX,two.invalid,MULTILINK".into(),
        ];
        app.action(Action::Nav(Page::Routing));
        app.search_edits[1].set_text("two");
        app.paint(1040.0, 740.0);
        assert!(app.hits.iter().any(|(_, a)| *a == Action::RuleDetails(1)));
        assert!(!app.hits.iter().any(|(_, a)| *a == Action::RuleDetails(0)));
        app.action(Action::ClearSearch);
        app.paint(1040.0, 740.0);
        assert!(app.hits.iter().any(|(_, a)| *a == Action::RuleDetails(0)));
        assert_eq!(app.search_edits[0].text(), "TWO");
        assert_eq!(app.settings.rules.len(), 2);
        app.action(Action::Nav(Page::Servers));
        app.search_edits[0].set_text("not found");
        app.paint(1040.0, 740.0);
        assert!(!app.hits.iter().any(|(_, a)| matches!(a, Action::Toggle(_))));
        assert!(app.hits.iter().any(|(_, a)| *a == Action::ClearSearch));
        assert_eq!(app.settings.nodes.len(), 2);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_bundle_selection_has_a_badge_and_a_manual_fallback() {
        let path = "/Applications/Example.app";
        let mut app = App::new(None);
        app.compact = false;
        app.page = Page::Routing;
        app.modal = Some(Modal::ProcessRule);
        app.edit.set_text(path);
        app.application_badges.insert(
            path.into(),
            Some(macos::ApplicationBadge {
                name: "Example".into(),
                icon: None,
            }),
        );
        app.paint(1040.0, 740.0);
        assert!(app.input_rect.is_none());
        for action in [Action::ChooseApplication, Action::ManualProcess] {
            assert!(app
                .hits
                .iter()
                .any(|(rect, a)| *a == action && rect.right() <= 1040.0 && rect.bottom() <= 740.0));
        }
        app.action(Action::ManualProcess);
        app.paint(1040.0, 740.0);
        assert!(app.input_rect.is_some());
        assert!(app.edit.text().is_empty());
        assert!(app.field_focused);
        let rule = multilink_core::rules_from_input(path, true, "MULTILINK")
            .unwrap()
            .remove(0);
        assert_eq!(
            rule,
            "PROCESS-PATH-WILDCARD,/Applications/Example.app/Contents/*,MULTILINK"
        );
        assert!(multilink_core::process_rule_matches(&rule, "Example Helper", "/Applications/Example.app/Contents/Frameworks/Example Helper.app/Contents/MacOS/Example Helper"));
    }

    #[test]
    fn server_action_buttons_win_over_the_row_hit_area() {
        let mut app = App::new(None);
        app.compact = false;
        app.page = Page::Servers;
        app.settings.nodes = multilink_core::parse_subscription(
            "vless://00000000-0000-4000-8000-000000000001@example.invalid:443#Long%20server%20name",
        )
        .unwrap();
        app.paint(1040.0, 740.0);
        for action in [Action::OpenServerDiagnostics(0), Action::ShareNode(0)] {
            let rect = app.hits.iter().find(|(_, a)| *a == action).unwrap().0;
            app.pointer = LogicalPoint::new(
                rect.left() + rect.size.width.0 / 2.0,
                rect.top() + rect.size.height.0 / 2.0,
            );
            assert_eq!(app.action_at_pointer(), Some(action));
        }
        app.page = Page::Routing;
        app.settings.rules = vec![
            "DOMAIN-SUFFIX,example.invalid,MULTILINK".into(),
            "RULE-SET,RU-SITES,DIRECT".into(),
        ];
        app.settings
            .disabled_rules
            .insert(multilink_core::rule_key(&app.settings.rules[1]));
        app.paint(1040.0, 740.0);
        for action in [
            Action::EditRule(1),
            Action::DeleteRule(1),
            Action::RuleDetails(1),
        ] {
            let rect = app.hits.iter().find(|(_, a)| *a == action).unwrap().0;
            app.pointer = LogicalPoint::new(
                rect.left() + rect.size.width.0 / 2.0,
                rect.top() + rect.size.height.0 / 2.0,
            );
            assert_eq!(app.action_at_pointer(), Some(action));
        }
        app.page = Page::Settings;
        app.offset = 999;
        app.paint(1040.0, 740.0);
        assert!(app.hits.iter().any(|(_, a)| *a == Action::ClearServers));
    }

    #[test]
    fn large_unicode_paste_has_bounded_layout_and_correct_caret_mapping() {
        let mut edit = TextEdit::new(4 * 1024 * 1024);
        edit.insert(&"абв😀".repeat(100_000));
        let mut text = TextSystem::new();
        let mut cache = TextCache::default();
        let mut c = Canvas {
            language: i18n::Language::Ru,
            tooltip: None,
            b: PaintBuilder::new(),
            text: &mut text,
            cache: &mut cache,
            hover: None,
            pressed: None,
            locked: false,
            busy: false,
            hits: Vec::new(),
            disabled_hits: Vec::new(),
        };
        let mut view = InputView::default();
        let mut scroll = 0.0;
        view.paint(
            &edit,
            &mut scroll,
            LogicalRect::from_xywh(0.0, 0.0, 604.0, 49.0),
            true,
            true,
            false,
            "",
            &mut c,
        );
        assert!(view.value.len() <= 1536);
        assert_eq!(view.index_at(f64::MAX), edit.caret());
        assert!(edit.text().is_char_boundary(view.index_at(0.0)));
        edit.set_caret(edit.text().len() / 2, false);
        view.paint(
            &edit,
            &mut scroll,
            LogicalRect::from_xywh(0.0, 0.0, 604.0, 49.0),
            true,
            true,
            false,
            "",
            &mut c,
        );
        assert!(view.value.len() <= 1536);
        assert!(edit.text().is_char_boundary(view.index_at(100.0)));
    }
    #[test]
    fn compact_controls_and_country_picker_are_available_without_a_window() {
        let mut app = App::new(None);
        app.compact = true;
        app.settings.nodes = multilink_core::parse_subscription(
            "vless://00000000-0000-4000-8000-000000000001@example.invalid:443#DE-01",
        )
        .unwrap();
        app.paint(390.0, 500.0);
        for target in [Action::Connect, Action::Expanded] {
            let rect = app
                .hits
                .iter()
                .find(|(_, action)| *action == target)
                .expect("compact control")
                .0;
            assert!(
                rect.left() >= 0.0
                    && rect.top() >= 0.0
                    && rect.right() <= 390.0
                    && rect.bottom() <= 500.0
            );
        }
        let circle = app
            .hits
            .iter()
            .find(|(_, action)| *action == Action::Connect)
            .unwrap()
            .0;
        app.pointer = LogicalPoint::new(circle.left() + 1.0, circle.top() + 1.0);
        assert_eq!(app.action_at_pointer(), None);
        app.pointer = LogicalPoint::new(
            circle.left() + circle.size.width.0 / 2.0,
            circle.top() + circle.size.height.0 / 2.0,
        );
        assert_eq!(app.action_at_pointer(), Some(Action::Connect));
        app.compact = false;
        app.page = Page::Routing;
        app.paint(1040.0, 740.0);
        assert!(app
            .hits
            .iter()
            .any(|(_, action)| *action == Action::AddRule));
        assert!(app
            .hits
            .iter()
            .any(|(_, action)| *action == Action::AddRuDomains));
        app.action(Action::AddRule);
        app.action(Action::RuleTarget);
        app.paint(1040.0, 740.0);
        let germany = app
            .rule_targets()
            .iter()
            .position(|(id, _)| id == "COUNTRY-DE")
            .unwrap();
        assert!(app
            .hits
            .iter()
            .any(|(_, action)| *action == Action::SelectRuleTarget(germany)));
        app.action(Action::SelectRuleTarget(germany));
        assert_eq!(app.rule_targets()[app.rule_target].0, "COUNTRY-DE");
        assert!(!app.selecting_target);
        let template = app.settings.nodes[0].clone();
        app.settings.nodes = multilink_core::COUNTRIES
            .iter()
            .take(30)
            .map(|(code, _, _)| {
                let mut node = template.clone();
                node.name = format!("{code}-01");
                node
            })
            .collect();
        app.action(Action::RuleTarget);
        app.paint(1040.0, 740.0);
        assert!(app.hits.iter().any(|(_, a)| *a == Action::TargetPage(1)));
        assert!(!app
            .hits
            .iter()
            .any(|(_, a)| *a == Action::SelectRuleTarget(20)));
        app.action(Action::TargetPage(1));
        app.paint(1040.0, 740.0);
        let rect = app
            .hits
            .iter()
            .find(|(_, a)| *a == Action::SelectRuleTarget(20))
            .expect("second page country")
            .0;
        assert!(rect.right() <= 1040.0 && rect.bottom() <= 740.0);
        app.action(Action::SelectRuleTarget(20));
        assert_eq!(app.target_page, 1);
    }
}
