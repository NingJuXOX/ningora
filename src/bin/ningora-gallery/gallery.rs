//! Declarative showcase for Ningora v0.4.0 built purely with `App` + `View`.
//! Also serves as a dogfooding testbed across default, lean, and full features.

use ningora::prelude::*;
#[cfg(feature = "file-dialog")]
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

const PAGES: [(Page, &str); 5] = [
    (Page::Controls, "基础控件"),
    (Page::Forms, "输入与表单"),
    (Page::Layout, "布局与列表"),
    (Page::Overlays, "浮层与动效"),
    (Page::System, "窗口与系统"),
];

const DENSITY_OPTIONS: [&str; 3] = ["紧凑", "标准", "宽松"];
const FORMAT_OPTIONS: [&str; 3] = ["JSON", "CSV", "Markdown"];
const TAGS: [&str; 8] = [
    "Rust",
    "Direct2D",
    "DirectWrite",
    "Fluent",
    "Windows",
    "IME",
    "UIA",
    "零 Panic",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Controls,
    Forms,
    Layout,
    Overlays,
    System,
}

impl Page {
    fn index(self) -> usize {
        match self {
            Self::Controls => 0,
            Self::Forms => 1,
            Self::Layout => 2,
            Self::Overlays => 3,
            Self::System => 4,
        }
    }

    fn from_index(index: usize) -> Option<Self> {
        PAGES.get(index).map(|(page, _)| *page)
    }
}

#[derive(Clone, Debug)]
enum Msg {
    SelectPage(Page),
    SetTheme(ThemeMode),
    CycleTheme,
    SetAccent([u8; 3]),
    BumpAction,
    TargetContextMenu,
    TargetDoubleClick,
    ToggleSwitch,
    ToggleSwitchRow,
    ToggleCheck,
    CycleMixed,
    PickDensity(usize),
    SetProgress(f32),
    ToggleSpinner,
    EditName(String),
    EditPort(String),
    EditHex(String),
    ApplyHexAccent,
    #[cfg(feature = "text-area")]
    EditNote(String),
    ToggleSelect,
    PickSelect(usize),
    ToggleDropdown,
    PickDropdown(usize),
    ToggleEmptyPreview,
    ToggleTag(usize),
    #[cfg(feature = "virtual-list")]
    SelectRow(usize),
    SetImageFit(ImageFit),
    TogglePopover,
    ClosePopover,
    PopoverAction(&'static str),
    ToggleRevealCard,
    TriggerToast,
    StartJob,
    JobFinished(usize),
    #[cfg(feature = "dialog")]
    ToggleModal,
    #[cfg(feature = "dialog")]
    CloseModal,
    #[cfg(feature = "dialog")]
    EditModalNote(String),
    #[cfg(feature = "dialog")]
    OpenDialog(bool),
    #[cfg(feature = "dialog")]
    DialogConfirmed(bool),
    #[cfg(feature = "dialog")]
    DialogCanceled,
    OpenChildWindow,
    ChildPing(usize, i32),
    SetPreviewDpi(Option<u32>),
    ToggleLargeFonts,
    UpdateWindowTitle,
    MinimizeWindow,
    #[cfg(feature = "file-dialog")]
    OpenFile,
    #[cfg(feature = "file-dialog")]
    SaveFile,
    #[cfg(feature = "file-dialog")]
    PickFolder,
    #[cfg(feature = "file-dialog")]
    FilePicked(&'static str, Option<PathBuf>),
    #[cfg(feature = "file-drop")]
    FilesDropped(Vec<PathBuf>),
    #[cfg(feature = "backdrop")]
    SetBackdrop(Backdrop),
}

struct State {
    page: Page,
    theme_mode: ThemeMode,
    accent: [u8; 3],
    clicks: usize,
    context_clicks: usize,
    double_clicks: usize,
    switch_on: bool,
    switch_row_on: bool,
    checked: bool,
    tri_state: CheckMark,
    density: usize,
    progress: f32,
    spinner_on: bool,
    name: String,
    port: String,
    hex_color: String,
    #[cfg(feature = "text-area")]
    note: String,
    select_open: bool,
    select_idx: usize,
    dropdown_open: bool,
    dropdown_idx: usize,
    show_empty: bool,
    selected_tags: [bool; TAGS.len()],
    #[cfg(feature = "virtual-list")]
    selected_row: Option<usize>,
    preview_image: Option<ImageData>,
    image_fit: ImageFit,
    popover_open: bool,
    reveal_shown: bool,
    busy: bool,
    jobs_done: usize,
    #[cfg(feature = "dialog")]
    modal_open: bool,
    #[cfg(feature = "dialog")]
    modal_note: String,
    custom_title: String,
    title_count: usize,
    child_windows: usize,
    preview_dpi: Option<u32>,
    large_fonts: bool,
    #[cfg(feature = "file-dialog")]
    last_picked: String,
    #[cfg(feature = "file-drop")]
    dropped_files: Vec<String>,
    #[cfg(feature = "backdrop")]
    backdrop: Backdrop,
    logs: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        let mut selected_tags = [false; TAGS.len()];
        selected_tags[0] = true;
        selected_tags[1] = true;
        Self {
            page: Page::Controls,
            theme_mode: ThemeMode::System,
            accent: ACCENTS[0].0,
            clicks: 0,
            context_clicks: 0,
            double_clicks: 0,
            switch_on: true,
            switch_row_on: false,
            checked: true,
            tri_state: CheckMark::Mixed,
            density: 1,
            progress: 0.62,
            spinner_on: false,
            name: "Ningora Demo".to_owned(),
            port: "8080".to_owned(),
            hex_color: "3B82F6".to_owned(),
            #[cfg(feature = "text-area")]
            note: "支持多行输入、选区、剪贴板与 IME 预编辑。\n试着在这里输入或粘贴内容。"
                .to_owned(),
            select_open: false,
            select_idx: 0,
            dropdown_open: false,
            dropdown_idx: 0,
            show_empty: false,
            selected_tags,
            #[cfg(feature = "virtual-list")]
            selected_row: None,
            preview_image: make_sample_image(),
            image_fit: ImageFit::Contain,
            popover_open: false,
            reveal_shown: true,
            busy: false,
            jobs_done: 0,
            #[cfg(feature = "dialog")]
            modal_open: false,
            #[cfg(feature = "dialog")]
            modal_note: "实时编辑的内容会直接写回应用状态。".to_owned(),
            custom_title: "Ningora 组件展示".to_owned(),
            title_count: 0,
            child_windows: 0,
            preview_dpi: None,
            large_fonts: false,
            #[cfg(feature = "file-dialog")]
            last_picked: "尚未选择文件或目录".to_owned(),
            #[cfg(feature = "file-drop")]
            dropped_files: Vec::new(),
            #[cfg(feature = "backdrop")]
            backdrop: Backdrop::Mica,
            logs: vec!["展示页已启动（声明式 App + View）。".to_owned()],
        }
    }
}

impl State {
    fn log(&mut self, entry: impl Into<String>) {
        self.logs.push(entry.into());
        if self.logs.len() > 24 {
            let extra = self.logs.len() - 24;
            self.logs.drain(..extra);
        }
    }
}

fn make_sample_image() -> Option<ImageData> {
    let w = 64u32;
    let h = 48u32;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let fx = x as f32 / (w - 1) as f32;
            let fy = y as f32 / (h - 1) as f32;
            let dx = fx - 0.5;
            let dy = (fy - 0.5) * 0.75;
            let ring = (dx * dx + dy * dy).sqrt();
            let (r, g, b) = if (ring - 0.24).abs() < 0.045 {
                (255u8, 255u8, 255u8)
            } else {
                let r = (36.0 + fx * 120.0 + (1.0 - fy) * 40.0) as u8;
                let g = (118.0 + (1.0 - fx) * 70.0 + fy * 45.0) as u8;
                let b = (210.0 + fx * 35.0) as u8;
                (r, g, b)
            };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    ImageData::from_rgba(w, h, rgba)
}

fn parse_hex_rgb(raw: &str) -> Option<[u8; 3]> {
    let hex = raw.trim().strip_prefix('#').unwrap_or(raw.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r, g, b])
}

fn group_card(title: &str, subtitle: &str, content: View<Msg>) -> View<Msg> {
    let header = if subtitle.is_empty() {
        View::text(title)
    } else {
        col![View::text(title), View::caption(subtitle)].gap(2.0)
    };
    View::card(col![header, View::divider(), content].gap(12.0)).padding(18.0)
}

fn header_bar(ctx: &ViewContext<'_>) -> View<Msg> {
    let mode = ctx.theme_mode();
    let accent = ctx.accent();
    let dpi_pct = ((ctx.dpi() as f32 / 96.0) * 100.0).round() as u32;
    let theme_buttons = row![
        theme_chip("系统", ThemeMode::System, mode, "theme-system"),
        theme_chip("浅色", ThemeMode::Light, mode, "theme-light"),
        theme_chip("深色", ThemeMode::Dark, mode, "theme-dark"),
    ]
    .gap(6.0);

    let swatches =
        row![]
            .gap(4.0)
            .align_items(Align::Center)
            .children(ACCENTS.iter().enumerate().map(|(i, (color, name))| {
                let rgb = *color;
                let selected = accent == rgb;
                View::color_choice(rgb, selected, Msg::SetAccent(rgb))
                    .accessible_name(format!("主题色 {name}"))
                    .tooltip(format!("切换主题色：{name}"))
                    .key(format!("accent-{i}"))
            }));

    col![
        row![
            row![
                View::title("Ningora"),
                View::badge("v0.4.0", BadgeTone::Accent),
                View::badge(
                    format!("{} DPI · {dpi_pct}%", ctx.dpi()),
                    BadgeTone::Neutral,
                )
                .tooltip("当前窗口 DPI（由 ViewContext::dpi 实时读取）")
                .key("dpi-badge"),
                View::caption(if ctx.is_dark() {
                    "深色模式"
                } else {
                    "浅色模式"
                }),
            ]
            .gap(8.0)
            .align_items(Align::Center),
            View::spacer(),
            row![
                theme_buttons,
                View::vertical_divider(),
                swatches,
                View::vertical_divider(),
                View::button("新建子窗口", Msg::OpenChildWindow)
                    .key("top-new-window")
                    .tooltip("通过 Context::open_window 打开独立子窗口"),
            ]
            .gap(8.0)
            .align_items(Align::Center)
            .stack_below(440.0),
        ]
        .gap(12.0)
        .align_items(Align::Center)
        .stack_below(680.0),
        View::divider(),
    ]
    .gap(12.0)
}

fn theme_chip(label: &str, mode: ThemeMode, current: ThemeMode, key: &str) -> View<Msg> {
    let view = if mode == current {
        View::primary_button(label, Msg::SetTheme(mode))
    } else {
        View::button(label, Msg::SetTheme(mode))
    };
    view.accessible_selected(mode == current).key(key)
}

fn page_controls(state: &State) -> View<Msg> {
    let pct = (state.progress * 100.0).round() as i32;
    col![
        group_card(
            "按钮与指针事件",
            "标准按钮角色、禁用态与左/右/双击回调",
            col![
                View::wrap_row()
                    .gap(8.0)
                    .row_gap(8.0)
                    .child(
                        View::button("普通按钮", Msg::BumpAction)
                            .key("btn-subtle")
                            .tooltip("左键点击计数 +1"),
                    )
                    .child(View::primary_button("主要按钮", Msg::BumpAction).key("btn-primary"))
                    .child(View::danger_button("危险按钮", Msg::BumpAction).key("btn-danger"))
                    .child(
                        View::button("禁用按钮", None)
                            .disabled(true)
                            .key("btn-disabled"),
                    ),
                row![
                    View::button("右键 / 双击目标", Msg::BumpAction)
                        .key("multi-target")
                        .on_context_menu(Msg::TargetContextMenu)
                        .on_double_click(Msg::TargetDoubleClick)
                        .tooltip("支持左键、右键菜单事件与左键双击"),
                    View::caption(format!(
                        "点击 {} · 右键 {} · 双击 {}",
                        state.clicks, state.context_clicks, state.double_clicks
                    ))
                    .key("target-stats"),
                ]
                .gap(12.0)
                .align_items(Align::Center)
                .stack_below(420.0),
                View::card(
                    col![
                        View::text("可点击卡片（通用 View::on_click）")
                            .tint(BadgeTone::Accent)
                            .text_align(TextAlign::Center),
                        View::caption("点击整张卡片可直接触发消息并自动带悬停高亮。")
                            .text_align(TextAlign::Center),
                    ]
                    .gap(4.0),
                )
                .padding(12.0)
                .on_click(Msg::BumpAction)
                .key("clickable-card"),
            ]
            .gap(12.0),
        ),
        group_card(
            "选择与开关",
            "开关、双态/三态复选框与单选组",
            col![
                row![
                    View::toggle(state.switch_on, Msg::ToggleSwitch).key("switch-standalone"),
                    View::text(if state.switch_on {
                        "开关：开启"
                    } else {
                        "开关：关闭"
                    }),
                    View::space(12.0),
                    View::checkbox(state.checked, "双态复选框", Msg::ToggleCheck).key("check-two"),
                    View::checkbox_mark(state.tri_state, "三态复选框", Msg::CycleMixed)
                        .key("check-mixed")
                        .tooltip("点击在 Off / On / Mixed 之间循环"),
                ]
                .gap(10.0)
                .align_items(Align::Center)
                .stack_below(520.0),
                View::switch_row(
                    "整行可点击开关",
                    "SwitchRow 作为单个可聚焦控件参与 Tab 和 UIA",
                    state.switch_row_on,
                    Msg::ToggleSwitchRow,
                )
                .padding_xy(8.0, 6.0)
                .key("switch-row"),
                View::divider(),
                View::caption(format!(
                    "单选组（当前：{}）",
                    DENSITY_OPTIONS[state.density]
                )),
                View::radio_group(
                    state.density,
                    DENSITY_OPTIONS
                        .iter()
                        .enumerate()
                        .map(|(i, label)| (*label, Msg::PickDensity(i))),
                ),
            ]
            .gap(10.0),
        ),
        group_card(
            "进度、加载与徽章",
            "滑块与进度条联动、按需启停 Spinner 与语义徽章",
            col![
                row![
                    View::slider(state.progress, Msg::SetProgress)
                        .key("progress-slider")
                        .grow(1.0),
                    View::badge(format!("{pct}%"), BadgeTone::Accent).key("progress-badge"),
                ]
                .gap(12.0)
                .align_items(Align::Center),
                View::progress(state.progress),
                row![
                    View::button(
                        if state.spinner_on {
                            "停止 Spinner"
                        } else {
                            "启动 Spinner"
                        },
                        Msg::ToggleSpinner,
                    )
                    .key("spinner-toggle"),
                    if state.spinner_on {
                        row![View::spinner(), View::caption("加载动画运行中")]
                            .gap(8.0)
                            .align_items(Align::Center)
                    } else {
                        View::caption("空闲状态（不占用帧动画）")
                    },
                ]
                .gap(12.0)
                .align_items(Align::Center),
                View::wrap_row()
                    .gap(8.0)
                    .row_gap(6.0)
                    .child(View::badge("Neutral 默认", BadgeTone::Neutral))
                    .child(View::badge("Accent 强调", BadgeTone::Accent))
                    .child(View::badge("Success 成功", BadgeTone::Success))
                    .child(View::badge("Warn 警告", BadgeTone::Warn))
                    .child(View::badge("Danger 危险", BadgeTone::Danger)),
            ]
            .gap(12.0),
        ),
    ]
    .gap(14.0)
}

fn page_forms(state: &State) -> View<Msg> {
    let parsed_hex = parse_hex_rgb(&state.hex_color);
    let preview_rgb = parsed_hex.unwrap_or([0x88, 0x88, 0x88]);

    #[cfg(feature = "text-area")]
    let note_section = {
        let chars = state.note.chars().count();
        let lines = state.note.lines().count().max(1);
        group_card(
            "多行文本编辑器",
            "支持光标选区、剪贴板与 IME 预编辑",
            col![
                View::text_area(&state.note, "输入多行文本...", Msg::EditNote)
                    .key("form-note")
                    .height(110.0),
                View::caption(format!("共 {chars} 字符 · {lines} 行")),
            ]
            .gap(8.0),
        )
    };
    #[cfg(not(feature = "text-area"))]
    let note_section = group_card(
        "多行文本编辑器",
        "",
        View::caption("当前构建未启用 `text-area` feature，多行编辑器已按特性裁剪。"),
    );

    col![
        group_card(
            "单行输入与过滤",
            "普通输入、数字过滤与十六进制色值",
            col![
                View::setting_row(
                    "显示名称",
                    "普通文本输入",
                    View::text_input(&state.name, "输入名称", Msg::EditName)
                        .key("form-name")
                        .width(200.0),
                ),
                View::setting_row(
                    "监听端口",
                    "TextFilter::Digits 仅允许数字",
                    View::text_input(&state.port, "1-65535", Msg::EditPort)
                        .text_filter(TextFilter::Digits)
                        .key("form-port")
                        .width(140.0),
                ),
                View::setting_row(
                    "自定义强调色",
                    "TextFilter::HexColor，输入 6 位十六进制",
                    row![
                        View::swatch(preview_rgb),
                        View::text_input(&state.hex_color, "3B82F6", Msg::EditHex)
                            .text_filter(TextFilter::HexColor)
                            .key("form-hex")
                            .width(108.0),
                        View::button("应用", Msg::ApplyHexAccent)
                            .disabled(parsed_hex.is_none())
                            .key("apply-hex"),
                    ]
                    .gap(8.0)
                    .align_items(Align::Center),
                ),
            ]
            .gap(12.0),
        ),
        note_section,
        group_card(
            "下拉选择对比",
            "内联展开 vs 悬浮层弹出",
            col![
                View::setting_row(
                    "内联 Select",
                    "展开时会推动下方行，但永不遮挡其他控件",
                    View::select(
                        state.select_idx,
                        state.select_open,
                        Msg::ToggleSelect,
                        FORMAT_OPTIONS
                            .iter()
                            .enumerate()
                            .map(|(i, label)| (*label, Msg::PickSelect(i))),
                    )
                    .key("inline-select")
                    .width(160.0),
                ),
                View::setting_row(
                    "悬浮 Dropdown",
                    "浮层弹出，不引发布局回流，支持 Esc/点外关闭",
                    View::dropdown(
                        state.dropdown_idx,
                        state.dropdown_open,
                        Msg::ToggleDropdown,
                        FORMAT_OPTIONS
                            .iter()
                            .enumerate()
                            .map(|(i, label)| (*label, Msg::PickDropdown(i))),
                    )
                    .key("float-dropdown")
                    .width(160.0),
                ),
            ]
            .gap(12.0),
        ),
        group_card(
            "空状态预览",
            "View::empty_state 居中占位组件",
            col![
                View::button(
                    if state.show_empty {
                        "隐藏空状态卡片"
                    } else {
                        "显示空状态卡片"
                    },
                    Msg::ToggleEmptyPreview,
                )
                .key("toggle-empty"),
                if state.show_empty {
                    View::empty_state("暂无匹配记录", "调整筛选条件或添加一条新内容")
                } else {
                    View::caption("点击按钮预览居中空状态效果。")
                },
            ]
            .gap(10.0),
        ),
    ]
    .gap(14.0)
}

fn page_layout(state: &State) -> View<Msg> {
    let selected_count = state.selected_tags.iter().filter(|on| **on).count();

    #[cfg(feature = "virtual-list")]
    let list_section = {
        let picked = state.selected_row;
        let summary = picked.map_or_else(
            || "点击任意行选中（仅构建可见行 + 缓冲）".to_owned(),
            |i| format!("已选中虚拟列表第 #{i} 行"),
        );
        group_card(
            "10,000 行虚拟列表",
            "View::virtual_list 按视口按需构建与绘制",
            col![
                View::caption(summary).key("vlist-status"),
                View::virtual_list(10_000, 34.0, move |i| {
                    let text = format!("虚拟条目 #{i:04}");
                    let btn = if picked == Some(i) {
                        View::primary_button(text, Msg::SelectRow(i))
                    } else {
                        View::button(text, Msg::SelectRow(i))
                    };
                    btn.key(format!("vrow-{i}")).height(34.0)
                })
                .height(210.0)
                .key("vlist"),
            ]
            .gap(8.0),
        )
    };
    #[cfg(not(feature = "virtual-list"))]
    let list_section = group_card(
        "10,000 行虚拟列表",
        "",
        View::caption("当前构建未启用 `virtual-list` feature，虚拟列表已按特性裁剪。"),
    );

    col![
        group_card(
            "Wrap Row 自动换行标签",
            "空间不足时自动折行并保留 row_gap",
            col![
                View::wrap_row()
                    .gap(8.0)
                    .row_gap(8.0)
                    .children(TAGS.iter().enumerate().map(|(i, label)| {
                        let btn = if state.selected_tags[i] {
                            View::primary_button(*label, Msg::ToggleTag(i))
                        } else {
                            View::button(*label, Msg::ToggleTag(i))
                        };
                        btn.key(format!("tag-{i}"))
                    })),
                View::caption(format!("已启用 {selected_count} / {} 个标签", TAGS.len())),
            ]
            .gap(10.0),
        ),
        group_card(
            "AutoGrid 与固定 3 列 Grid",
            "自适应列数网格与等宽三列网格",
            col![
                View::auto_grid(170.0)
                    .gap(10.0)
                    .row_gap(10.0)
                    .child(metric_card("构建方式", "声明式 App"))
                    .child(metric_card("渲染后端", "D2D / DirectWrite"))
                    .child(metric_card("无障碍", "AccessKit / UIA")),
                View::grid(3)
                    .gap(8.0)
                    .row_gap(8.0)
                    .child(View::badge("Col 1", BadgeTone::Neutral))
                    .child(View::badge("Col 2", BadgeTone::Accent))
                    .child(View::badge("Col 3", BadgeTone::Success)),
            ]
            .gap(12.0),
        ),
        group_card(
            "局部滚动区域（ScrollArea）",
            "独立维护滚动偏移，到底后冒泡给外层页面",
            View::scroll_area(
                col![]
                    .gap(6.0)
                    .padding(10.0)
                    .children((1..=12).map(|i| View::text(format!("局部滚动示例行 #{i}")))),
            )
            .height(110.0)
            .key("local-scroll"),
        ),
        list_section,
    ]
    .gap(14.0)
}

fn metric_card(title: &str, value: &str) -> View<Msg> {
    View::card(col![View::caption(title), View::text(value)].gap(4.0)).padding(12.0)
}

fn page_overlays(state: &State, ctx: &mut ViewContext<'_>) -> View<Msg> {
    let reveal_goal = if state.reveal_shown { 1.0 } else { 0.0 };
    let reveal = ctx.animate("overlay-reveal", reveal_goal, Motion::ease_out(220));

    let image_view = match &state.preview_image {
        Some(data) => View::image(data.clone())
            .image_fit(state.image_fit)
            .width(196.0)
            .height(112.0),
        None => View::caption("示例位图生成失败"),
    };

    #[cfg(feature = "dialog")]
    let modal_row = row![
        View::primary_button("响应式 Modal (Ctrl+M)", Msg::ToggleModal).key("open-modal"),
        View::button("确认 Dialog", Msg::OpenDialog(false)).key("open-dialog"),
        View::danger_button("危险 Dialog", Msg::OpenDialog(true)).key("open-danger-dialog"),
    ]
    .gap(8.0);
    #[cfg(not(feature = "dialog"))]
    let modal_row = View::caption("当前构建未启用 `dialog` feature，Modal 与 Dialog 已裁剪。");

    let pop_content = col![
        View::caption("浮动 Popover 菜单"),
        View::button("刷新指标", Msg::PopoverAction("刷新指标")).key("pop-refresh"),
        View::button("复制摘要", Msg::PopoverAction("复制摘要")).key("pop-copy"),
        View::danger_button("关闭浮层", Msg::ClosePopover).key("pop-close"),
    ]
    .padding(10.0)
    .gap(6.0)
    .width(180.0);

    col![
        group_card(
            "浮层与模态框",
            "Popover、Toast、响应式 Modal 与命令式 Dialog",
            col![
                row![
                    View::popover(
                        state.popover_open,
                        Msg::ClosePopover,
                        View::button("打开 Popover", Msg::TogglePopover).key("open-popover"),
                        pop_content,
                    ),
                    View::button("弹出 Toast", Msg::TriggerToast).key("trigger-toast"),
                ]
                .gap(10.0)
                .align_items(Align::Center),
                modal_row,
            ]
            .gap(12.0),
        ),
        group_card(
            "图片与适配模式（ImageData）",
            "RGBA 位图按内容 key 缓存于 Direct2D",
            row![
                View::card(image_view).padding(8.0),
                col![
                    View::caption("支持 Contain / Cover / Fill 三种缩放适配模式。"),
                    View::radio_group(
                        match state.image_fit {
                            ImageFit::Contain => 0,
                            ImageFit::Cover => 1,
                            ImageFit::Fill => 2,
                        },
                        [
                            ("Contain 保持比例", Msg::SetImageFit(ImageFit::Contain)),
                            ("Cover 裁剪填满", Msg::SetImageFit(ImageFit::Cover)),
                            ("Fill 拉伸填满", Msg::SetImageFit(ImageFit::Fill)),
                        ],
                    ),
                ]
                .gap(8.0)
                .grow(1.0),
            ]
            .gap(12.0)
            .align_items(Align::Center)
            .stack_below(420.0),
        ),
        group_card(
            "异步任务与命名动效",
            "Context::spawn 后台线程与 ViewContext::animate 轨道",
            col![
                row![
                    View::button(
                        if state.busy {
                            "任务执行中..."
                        } else {
                            "运行后台任务"
                        },
                        Msg::StartJob,
                    )
                    .disabled(state.busy)
                    .key("run-job"),
                    if state.busy {
                        View::spinner()
                    } else {
                        View::badge(format!("已完成 {}", state.jobs_done), BadgeTone::Success)
                            .key("jobs-badge")
                    },
                    View::spacer(),
                    View::button(
                        if state.reveal_shown {
                            "收起动画卡片"
                        } else {
                            "展开动画卡片"
                        },
                        Msg::ToggleRevealCard,
                    )
                    .key("toggle-reveal"),
                ]
                .gap(10.0)
                .align_items(Align::Center),
                View::card(
                    col![
                        View::text("ViewContext::animate 命名轨道"),
                        View::caption("通过 opacity 与 translate_y 协同插值，并自动同步命中区域。"),
                    ]
                    .gap(4.0),
                )
                .padding(12.0)
                .opacity(reveal)
                .translate_y((1.0 - reveal) * 10.0),
            ]
            .gap(10.0),
        ),
    ]
    .gap(14.0)
}

fn page_system(state: &State) -> View<Msg> {
    #[cfg(feature = "file-dialog")]
    let file_dialog_section = group_card(
        "原生文件对话框（file-dialog）",
        "STA COM 对话框，在后台线程执行不阻塞 UI",
        col![
            row![
                View::button("打开文件...", Msg::OpenFile).key("fd-open"),
                View::button("保存文件...", Msg::SaveFile).key("fd-save"),
                View::button("选择目录...", Msg::PickFolder).key("fd-folder"),
            ]
            .gap(8.0),
            View::caption(format!("最近选择：{}", state.last_picked)).key("fd-result"),
        ]
        .gap(10.0),
    );
    #[cfg(not(feature = "file-dialog"))]
    let file_dialog_section = group_card(
        "原生文件对话框（file-dialog）",
        "",
        View::caption("当前构建未启用 `file-dialog` feature。"),
    );

    #[cfg(feature = "file-drop")]
    let file_drop_section = {
        let content = if state.dropped_files.is_empty() {
            View::caption("把资源管理器中的任意文件拖进窗口即可在此列出路径。")
        } else {
            col![]
                .gap(4.0)
                .children(state.dropped_files.iter().map(|p| View::mono(p.clone())))
        };
        group_card("文件拖放（file-drop）", "WM_DROPFILES 可选特性", content)
    };
    #[cfg(not(feature = "file-drop"))]
    let file_drop_section = group_card(
        "文件拖放（file-drop）",
        "",
        View::caption("当前构建未启用 `file-drop` feature。"),
    );

    #[cfg(feature = "backdrop")]
    let backdrop_section = group_card(
        "窗口背景材质（backdrop）",
        "运行时通过 Context::set_backdrop 动态切换 DWM 材质",
        View::radio_group(
            match state.backdrop {
                Backdrop::None => 0,
                Backdrop::Mica => 1,
                Backdrop::MicaAlt => 2,
                Backdrop::Acrylic => 3,
            },
            [
                ("None 纯色", Msg::SetBackdrop(Backdrop::None)),
                ("Mica 云母", Msg::SetBackdrop(Backdrop::Mica)),
                ("MicaAlt 标签云母", Msg::SetBackdrop(Backdrop::MicaAlt)),
                ("Acrylic 亚克力", Msg::SetBackdrop(Backdrop::Acrylic)),
            ],
        ),
    );
    #[cfg(not(feature = "backdrop"))]
    let backdrop_section = group_card(
        "窗口背景材质（backdrop）",
        "",
        View::caption("当前构建未启用 `backdrop` feature。"),
    );

    col![
        group_card(
            "多窗口与宿主命令",
            "同线程多窗口共享消息泵、AppSender 回传与动态 DPI/字号",
            col![
                row![
                    View::primary_button("打开独立子窗口", Msg::OpenChildWindow)
                        .key("open-child-window"),
                    View::button("更新主窗口标题", Msg::UpdateWindowTitle).key("update-title"),
                    View::button("最小化窗口", Msg::MinimizeWindow).key("minimize-win"),
                ]
                .gap(8.0),
                row![
                    View::caption("DPI 预览："),
                    View::button("跟随", Msg::SetPreviewDpi(None)).key("dpi-follow"),
                    View::button("100%", Msg::SetPreviewDpi(Some(96))).key("dpi-96"),
                    View::button("125%", Msg::SetPreviewDpi(Some(120))).key("dpi-120"),
                    View::button("150%", Msg::SetPreviewDpi(Some(144))).key("dpi-144"),
                    View::vertical_divider(),
                    View::button(
                        if state.large_fonts {
                            "恢复标准字号"
                        } else {
                            "切换大字号"
                        },
                        Msg::ToggleLargeFonts,
                    )
                    .key("toggle-fonts"),
                ]
                .gap(8.0)
                .align_items(Align::Center),
                View::caption(format!(
                    "已打开子窗口次数：{} · 预览 DPI：{:?} · 当前标题：{}",
                    state.child_windows, state.preview_dpi, state.custom_title
                ))
                .key("system-stats"),
            ]
            .gap(10.0),
        ),
        backdrop_section,
        file_dialog_section,
        file_drop_section,
        group_card(
            "最近事件日志",
            "记录最近 24 条交互与系统事件",
            View::scroll_area(
                col![].gap(4.0).padding(10.0).children(
                    state
                        .logs
                        .iter()
                        .rev()
                        .map(|line| View::caption(line.clone()))
                ),
            )
            .height(140.0)
            .key("event-log"),
        ),
    ]
    .gap(14.0)
}

fn view(state: &State, ctx: &mut ViewContext<'_>) -> View<Msg> {
    let nav_items = PAGES
        .iter()
        .map(|(page, label)| (*label, Msg::SelectPage(*page)));
    let content = match state.page {
        Page::Controls => page_controls(state),
        Page::Forms => page_forms(state),
        Page::Layout => page_layout(state),
        Page::Overlays => page_overlays(state, ctx),
        Page::System => page_system(state),
    };

    let body = if ctx.size().width >= 760.0 {
        let rail = col![
            View::caption("组件分类"),
            View::navigation(state.page.index(), nav_items),
            View::divider(),
            View::caption("Ctrl+1..5 切页"),
            View::caption("Ctrl+T 切主题"),
            View::caption("F2 调试网格"),
        ]
        .gap(10.0)
        .width(164.0)
        .shrink(0.0);
        row![rail, content.max_width(780.0).grow(1.0)]
            .gap(20.0)
            .align_items(Align::Start)
    } else {
        col![View::tabs(state.page.index(), nav_items), content].gap(12.0)
    };

    let shell = col![header_bar(ctx), body].padding(20.0).gap(16.0);

    #[cfg(feature = "dialog")]
    let shell = shell.with_modal(
        state.modal_open,
        Msg::CloseModal,
        col![
            View::title("响应式 Modal"),
            View::caption("弹窗内容实时绑定应用状态，背景点击与滚动已锁定。"),
            View::text_input(&state.modal_note, "输入备注", Msg::EditModalNote).key("modal-input"),
            row![
                View::spacer(),
                View::primary_button("完成", Msg::CloseModal).key("modal-done"),
            ],
        ]
        .padding(20.0)
        .gap(12.0),
    );

    shell
}

fn child_window_scene(index: usize, parent: AppSender<Msg>) -> Box<dyn ningora::frame::Scene> {
    #[derive(Clone)]
    enum ChildMsg {
        Add,
        Reset,
        Edit(String),
        PingParent,
        Close,
    }
    struct ChildState {
        count: i32,
        note: String,
    }

    App::new(
        format!("Ningora 子窗口 #{index}"),
        ChildState {
            count: 0,
            note: "独立状态，支持通过 AppSender 回传消息".to_owned(),
        },
    )
    .size(400, 270)
    .min_size(280, 200)
    .view(move |s| {
        col![
            View::title(format!("便签子窗口 #{index}")),
            View::text_input(&s.note, "随便写点什么...", ChildMsg::Edit).key("child-note"),
            row![
                View::badge(format!("计数 {}", s.count), BadgeTone::Accent),
                View::spacer(),
                View::button("归零", ChildMsg::Reset),
                View::primary_button("+1", ChildMsg::Add),
            ]
            .gap(8.0)
            .align_items(Align::Center),
            View::spacer(),
            row![
                View::button("发消息回主窗口", ChildMsg::PingParent),
                View::spacer(),
                View::button("关闭此窗口", ChildMsg::Close),
            ],
        ]
        .padding(20.0)
        .gap(12.0)
    })
    .update_with(move |s, msg, ctx| match msg {
        ChildMsg::Add => s.count += 1,
        ChildMsg::Reset => s.count = 0,
        ChildMsg::Edit(text) => s.note = text,
        ChildMsg::PingParent => {
            let _sent = parent.send(Msg::ChildPing(index, s.count));
        }
        ChildMsg::Close => ctx.close(),
    })
    .into_scene()
}

fn update(state: &mut State, msg: Msg, ctx: &mut Context<Msg>) {
    match msg {
        Msg::SelectPage(page) => {
            state.page = page;
            state.popover_open = false;
            state.dropdown_open = false;
            state.select_open = false;
        }
        Msg::SetTheme(mode) => {
            state.theme_mode = mode;
            ctx.set_theme(mode);
            state.log(format!("切换主题模式：{:?}", mode));
        }
        Msg::CycleTheme => {
            let next = match state.theme_mode {
                ThemeMode::System => ThemeMode::Light,
                ThemeMode::Light => ThemeMode::Dark,
                ThemeMode::Dark => ThemeMode::System,
            };
            state.theme_mode = next;
            ctx.set_theme(next);
            state.log(format!("快捷键切换主题：{:?}", next));
        }
        Msg::SetAccent(rgb) => {
            state.accent = rgb;
            ctx.set_accent(rgb);
            state.hex_color = format!("{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
            state.log(format!("切换主题色：#{}", state.hex_color));
        }
        Msg::BumpAction => state.clicks += 1,
        Msg::TargetContextMenu => {
            state.context_clicks += 1;
            state.log("触发右键菜单事件");
        }
        Msg::TargetDoubleClick => {
            state.double_clicks += 1;
            state.log("触发左键双击事件");
        }
        Msg::ToggleSwitch => state.switch_on = !state.switch_on,
        Msg::ToggleSwitchRow => state.switch_row_on = !state.switch_row_on,
        Msg::ToggleCheck => state.checked = !state.checked,
        Msg::CycleMixed => {
            state.tri_state = match state.tri_state {
                CheckMark::Off => CheckMark::On,
                CheckMark::On => CheckMark::Mixed,
                CheckMark::Mixed => CheckMark::Off,
            };
        }
        Msg::PickDensity(i) => state.density = i,
        Msg::SetProgress(value) => state.progress = value.clamp(0.0, 1.0),
        Msg::ToggleSpinner => state.spinner_on = !state.spinner_on,
        Msg::EditName(value) => state.name = value,
        Msg::EditPort(value) => state.port = value,
        Msg::EditHex(value) => state.hex_color = value,
        Msg::ApplyHexAccent => {
            if let Some(rgb) = parse_hex_rgb(&state.hex_color) {
                state.accent = rgb;
                ctx.set_accent(rgb);
                ctx.toast(format!(
                    "已应用强调色 #{:02X}{:02X}{:02X}",
                    rgb[0], rgb[1], rgb[2]
                ));
            }
        }
        #[cfg(feature = "text-area")]
        Msg::EditNote(value) => state.note = value,
        Msg::ToggleSelect => state.select_open = !state.select_open,
        Msg::PickSelect(i) => {
            state.select_idx = i;
            state.select_open = false;
        }
        Msg::ToggleDropdown => state.dropdown_open = !state.dropdown_open,
        Msg::PickDropdown(i) => {
            state.dropdown_idx = i;
            state.dropdown_open = false;
        }
        Msg::ToggleEmptyPreview => state.show_empty = !state.show_empty,
        Msg::ToggleTag(i) => {
            if let Some(slot) = state.selected_tags.get_mut(i) {
                *slot = !*slot;
            }
        }
        #[cfg(feature = "virtual-list")]
        Msg::SelectRow(i) => state.selected_row = Some(i),
        Msg::SetImageFit(fit) => state.image_fit = fit,
        Msg::TogglePopover => state.popover_open = !state.popover_open,
        Msg::ClosePopover => state.popover_open = false,
        Msg::PopoverAction(name) => {
            state.popover_open = false;
            ctx.toast(format!("已执行：{name}"));
            state.log(format!("Popover 动作：{name}"));
        }
        Msg::ToggleRevealCard => state.reveal_shown = !state.reveal_shown,
        Msg::TriggerToast => ctx.toast("这是一条来自 Context::toast 的状态提示"),
        Msg::StartJob => {
            if state.busy {
                return;
            }
            state.busy = true;
            let next_count = state.jobs_done + 1;
            if ctx
                .spawn(move || {
                    thread::sleep(Duration::from_millis(40));
                    Msg::JobFinished(next_count)
                })
                .is_err()
            {
                state.busy = false;
                ctx.toast("启动后台任务失败");
            }
        }
        Msg::JobFinished(count) => {
            state.busy = false;
            state.jobs_done = count;
            ctx.toast(format!("后台任务 #{count} 已完成"));
            state.log(format!("后台任务 #{count} 返回结果"));
        }
        #[cfg(feature = "dialog")]
        Msg::ToggleModal => state.modal_open = !state.modal_open,
        #[cfg(feature = "dialog")]
        Msg::CloseModal => state.modal_open = false,
        #[cfg(feature = "dialog")]
        Msg::EditModalNote(value) => state.modal_note = value,
        #[cfg(feature = "dialog")]
        Msg::OpenDialog(danger) => {
            let dialog = if danger {
                Dialog::new("执行危险操作？")
                    .description("演示 danger 样式与默认聚焦取消按钮。")
                    .confirm("确认执行", Msg::DialogConfirmed(true))
                    .cancel("取消", Msg::DialogCanceled)
                    .danger()
            } else {
                Dialog::new("确认保存更改？")
                    .description("演示命令式 Context::dialog 双按钮弹窗。")
                    .confirm("确定", Msg::DialogConfirmed(false))
                    .cancel("取消", Msg::DialogCanceled)
            };
            ctx.dialog(dialog);
        }
        #[cfg(feature = "dialog")]
        Msg::DialogConfirmed(danger) => {
            let label = if danger {
                "危险确认"
            } else {
                "普通确认"
            };
            ctx.toast(format!("已确认：{label}"));
            state.log(format!("Dialog 确认：{label}"));
        }
        #[cfg(feature = "dialog")]
        Msg::DialogCanceled => state.log("Dialog 已取消"),
        Msg::OpenChildWindow => {
            state.child_windows += 1;
            let idx = state.child_windows;
            ctx.open_window(child_window_scene(idx, ctx.sender()));
            state.log(format!("请求打开子窗口 #{idx}"));
        }
        Msg::ChildPing(idx, count) => {
            let text = format!("收到子窗口 #{idx} 消息：计数 {count}");
            ctx.toast(text.clone());
            state.log(text);
        }
        Msg::SetPreviewDpi(dpi) => {
            state.preview_dpi = dpi;
            ctx.set_preview_dpi(dpi);
            state.log(format!("切换 DPI 预览：{dpi:?}"));
        }
        Msg::ToggleLargeFonts => {
            state.large_fonts = !state.large_fonts;
            let tokens = if state.large_fonts {
                ThemeTokens::new()
                    .title_size(26.0)
                    .body_size(16.0)
                    .caption_size(13.5)
                    .mono_size(18.0)
            } else {
                ThemeTokens::default()
            };
            ctx.set_tokens(tokens);
            state.log(if state.large_fonts {
                "切换为大字号 ThemeTokens"
            } else {
                "恢复默认字号 ThemeTokens"
            });
        }
        Msg::UpdateWindowTitle => {
            state.title_count += 1;
            let title = format!("Ningora 组件展示 (#{})", state.title_count);
            state.custom_title = title.clone();
            ctx.set_title(title);
        }
        Msg::MinimizeWindow => ctx.minimize(),
        #[cfg(feature = "file-dialog")]
        Msg::OpenFile => {
            let _started = ctx.open_file(
                "选择文件",
                vec![("所有文件".into(), "*.*".into())],
                |picked| Msg::FilePicked("打开文件", picked),
            );
        }
        #[cfg(feature = "file-dialog")]
        Msg::SaveFile => {
            let _started = ctx.save_file(
                "保存文件",
                "demo.txt",
                vec![("文本文件".into(), "*.txt".into())],
                |picked| Msg::FilePicked("保存文件", picked),
            );
        }
        #[cfg(feature = "file-dialog")]
        Msg::PickFolder => {
            let _started =
                ctx.pick_folder("选择目录", |picked| Msg::FilePicked("选择目录", picked));
        }
        #[cfg(feature = "file-dialog")]
        Msg::FilePicked(action, picked) => {
            let desc = picked
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "用户已取消".to_owned());
            state.last_picked = format!("{action} → {desc}");
            state.log(state.last_picked.clone());
        }
        #[cfg(feature = "file-drop")]
        Msg::FilesDropped(paths) => {
            let count = paths.len();
            state.dropped_files = paths.into_iter().map(|p| p.display().to_string()).collect();
            state.page = Page::System;
            ctx.toast(format!("收到拖放文件 {count} 个"));
            state.log(format!("拖放接收 {count} 个文件"));
        }
        #[cfg(feature = "backdrop")]
        Msg::SetBackdrop(backdrop) => {
            state.backdrop = backdrop;
            ctx.set_backdrop(backdrop);
            state.log(format!("切换背景材质：{backdrop:?}"));
        }
    }
}

pub fn run() -> ningora::Result<()> {
    app().run()
}

fn app() -> BoxedApp<State, Msg> {
    let builder = App::new("Ningora 组件展示", State::default())
        .size(960, 700)
        .min_size(520, 420)
        .on_key(|vk, mods| {
            if !mods.ctrl || mods.alt || mods.win {
                return None;
            }
            if (0x31..=0x35).contains(&vk) {
                return Page::from_index((vk - 0x31) as usize).map(Msg::SelectPage);
            }
            if vk == 0x54 {
                return Some(Msg::CycleTheme);
            }
            #[cfg(feature = "dialog")]
            if vk == 0x4D {
                return Some(Msg::ToggleModal);
            }
            None
        });

    #[cfg(feature = "backdrop")]
    let builder = builder.backdrop(Backdrop::Mica);

    #[cfg(feature = "file-drop")]
    let builder = builder.on_drop_files(|paths| Some(Msg::FilesDropped(paths)));

    builder.view_with(view).update_with(update).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ningora::debug::IssueKind;

    fn assert_no_duplicate_keys<S: 'static, M: Clone + 'static>(
        app: &ningora::testing::TestApp<S, M>,
    ) {
        let duplicates: Vec<_> = app
            .snapshot()
            .issues
            .into_iter()
            .filter(|issue| issue.kind == IssueKind::DuplicateKey)
            .collect();
        assert!(
            duplicates.is_empty(),
            "duplicate keys found: {duplicates:?}"
        );
    }

    #[test]
    fn navigation_shortcuts_theme_and_responsive_layout() -> ningora::Result<()> {
        let mut app = app().test();
        assert_no_duplicate_keys(&app);

        app.click("accent-1")?;
        assert_eq!(app.state().accent, ACCENTS[1].0);
        app.click("theme-dark")?;
        assert_eq!(app.state().theme_mode, ThemeMode::Dark);

        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert!(app.press_key(0x32, ctrl));
        assert_eq!(app.state().page, Page::Forms);
        assert_no_duplicate_keys(&app);

        // Narrow layout switches from sidebar navigation to top tabs.
        app.resize(520, 640);
        assert_no_duplicate_keys(&app);

        assert!(app.press_key(0x54, ctrl));
        assert_eq!(app.state().theme_mode, ThemeMode::System);
        Ok(())
    }

    #[test]
    fn controls_pointer_events_and_overlays() -> ningora::Result<()> {
        let mut app = app().test();
        app.click("check-mixed")?;
        assert_eq!(app.state().tri_state, CheckMark::Off);
        app.click("clickable-card")?;
        assert_eq!(app.state().clicks, 1);
        app.right_click("multi-target")?;
        app.double_click("multi-target")?;
        assert_eq!(app.state().context_clicks, 1);
        assert_eq!(app.state().double_clicks, 1);

        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert!(app.press_key(0x34, ctrl));
        app.click("open-popover")?;
        assert!(app.state().popover_open);
        app.click("pop-refresh")?;
        assert!(!app.state().popover_open);

        app.click("run-job")?;
        app.wait_for(Duration::from_secs(2), |s| !s.busy)?;
        assert_eq!(app.state().jobs_done, 1);
        Ok(())
    }

    #[cfg(feature = "dialog")]
    #[test]
    fn reactive_modal_and_imperative_dialog() -> ningora::Result<()> {
        let mut app = app().test();
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert!(app.press_key(0x4D, ctrl));
        assert!(app.state().modal_open);
        app.click("modal-done")?;
        assert!(!app.state().modal_open);

        assert!(app.press_key(0x34, ctrl));
        app.click("open-dialog")?;
        app.click("confirm")?;
        assert!(app
            .state()
            .logs
            .iter()
            .any(|line| line.contains("普通确认")));
        Ok(())
    }

    #[cfg(feature = "virtual-list")]
    #[test]
    fn virtual_list_selects_visible_row() -> ningora::Result<()> {
        let mut app = app().test();
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert!(app.press_key(0x33, ctrl));
        assert_no_duplicate_keys(&app);
        app.click("vrow-0")?;
        assert_eq!(app.state().selected_row, Some(0));
        Ok(())
    }

    #[test]
    fn opens_child_window_from_system_page() -> ningora::Result<()> {
        let mut app = app().test();
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        assert!(app.press_key(0x35, ctrl));
        app.click("open-child-window")?;
        assert_eq!(app.opened_windows(), ["Ningora 子窗口 #1"]);
        Ok(())
    }
}
