mod api;
mod config;
mod launcher;
mod series;

use api::{ApiClient, Room};
use config::Kind;
use eframe::egui;
use egui_plot::{Line, Plot, Polygon};
use launcher::Launcher;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use series::{Sample, Series};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 界面配色：深色 / 浅色两套，跟随系统切换
#[derive(Clone)]
struct Theme {
    dark: bool,
    bg: egui::Color32,
    card: egui::Color32,
    hover: egui::Color32,
    input: egui::Color32,
    line: egui::Color32,
    text: egui::Color32,
    muted: egui::Color32,
    up: egui::Color32,
    up_soft: egui::Color32,
    short: egui::Color32,
    long: egui::Color32,
    ok: egui::Color32,
    warn: egui::Color32,
    bad: egui::Color32,
    /// 折线图面积填充
    area: egui::Color32,
    /// 状态胶囊底色
    pill: egui::Color32,
    /// 卡片阴影
    card_shadow: egui::Shadow,
}

impl Theme {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: egui::Color32::from_rgb(0x17, 0x18, 0x1C),
                card: egui::Color32::from_rgb(0x1E, 0x20, 0x25),
                hover: egui::Color32::from_rgb(0x2A, 0x2D, 0x33),
                input: egui::Color32::from_rgb(0x10, 0x11, 0x14),
                line: egui::Color32::from_rgba_premultiplied(26, 26, 26, 26),
                text: egui::Color32::from_rgb(0xF2, 0xF3, 0xF5),
                muted: egui::Color32::from_rgb(0x8A, 0x8D, 0x93),
                up: egui::Color32::from_rgb(226, 75, 74),
                up_soft: egui::Color32::from_rgb(240, 149, 149),
                short: egui::Color32::from_rgb(239, 159, 39),
                long: egui::Color32::from_rgb(85, 183, 235),
                ok: egui::Color32::from_rgb(96, 190, 120),
                warn: egui::Color32::from_rgb(239, 159, 39),
                bad: egui::Color32::from_rgb(226, 75, 74),
                area: egui::Color32::from_rgba_unmultiplied(226, 75, 74, 36),
                pill: egui::Color32::from_rgba_unmultiplied(255, 255, 255, 10),
                card_shadow: egui::Shadow {
                    offset: [0, 2],
                    blur: 14,
                    spread: 0,
                    color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                },
            }
        } else {
            Self {
                dark,
                bg: egui::Color32::from_rgb(0xF2, 0xF3, 0xF5),
                card: egui::Color32::from_rgb(0xFF, 0xFF, 0xFF),
                hover: egui::Color32::from_rgb(0xE8, 0xEA, 0xED),
                input: egui::Color32::from_rgb(0xFF, 0xFF, 0xFF),
                line: egui::Color32::from_rgba_premultiplied(0, 0, 0, 36),
                text: egui::Color32::from_rgb(0x1B, 0x1D, 0x22),
                muted: egui::Color32::from_rgb(0x6B, 0x6F, 0x76),
                up: egui::Color32::from_rgb(0xA3, 0x2D, 0x2D),
                up_soft: egui::Color32::from_rgb(0xA3, 0x2D, 0x2D),
                short: egui::Color32::from_rgb(0x85, 0x4F, 0x0B),
                long: egui::Color32::from_rgb(0x18, 0x5F, 0xA5),
                ok: egui::Color32::from_rgb(0x0F, 0x6E, 0x56),
                warn: egui::Color32::from_rgb(0x85, 0x4F, 0x0B),
                bad: egui::Color32::from_rgb(0xA3, 0x2D, 0x2D),
                area: egui::Color32::from_rgba_unmultiplied(163, 45, 45, 30),
                pill: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 10),
                card_shadow: egui::Shadow {
                    offset: [0, 1],
                    blur: 12,
                    spread: 0,
                    color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, 30),
                },
            }
        }
    }

    fn label(&self) -> &'static str {
        if self.dark { "深色" } else { "浅色" }
    }
}

/// 读取 Windows 系统主题；true = 深色
#[cfg(windows)]
fn read_system_dark() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    let hk = winreg::RegKey::predef(HKEY_CURRENT_USER);
    hk.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|v| v == 0)
        .unwrap_or(true)
}

#[cfg(not(windows))]
fn read_system_dark() -> bool { true }

/// 按设置决定深色/浅色：手动选过就听用户的，只有 system（或空值）才跟系统
fn theme_dark_for(mode: &str) -> bool {
    match mode {
        "dark" => true,
        "light" => false,
        _ => read_system_dark(),
    }
}

fn next_theme_mode(dark: bool) -> &'static str {
    if dark { "light" } else { "dark" }
}

/// 是否跟随系统配色：只有 system（或未知值）才跟随，手动选过深色/浅色就固定住
fn follows_system(mode: &str) -> bool {
    !matches!(mode, "dark" | "light")
}

const DEFAULT_PORT: u16 = 2356;

/// 持久化到 data/gui-settings.json 的设置
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Config {
    base_url: String,
    username: String,
    password: String,
    poll_ms: u64,
    max_points: usize,
    ma_short: usize,
    ma_long: usize,
    auto_launch: bool,
    /// 播放器程序路径（ffplay/mpv/PotPlayer 等）；空 = 系统默认关联程序
    player_path: String,
    /// 播放器窗口 [左, 上, 宽, 高]；播放器退出时自动记住，下次按此打开
    player_geometry: Option<[i32; 4]>,
    /// 录制文件保存目录；空 = 程序同目录下的「录播文件」
    work_dir: String,
    /// 点关闭按钮时只最小化，录制核心继续跑（从任务栏点回来即可）
    minimize_on_close: bool,
    /// 界面配色：system 跟随系统 / dark 深色 / light 浅色；手动选过就不再跟系统
    theme_mode: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            base_url: format!("http://localhost:{DEFAULT_PORT}"),
            username: String::new(),
            password: String::new(),
            poll_ms: 2000,
            max_points: 180,
            ma_short: 3,
            ma_long: 10,
            auto_launch: true,
            player_path: String::new(),
            player_geometry: None,
            work_dir: String::new(),
            minimize_on_close: false,
            theme_mode: "system".into(),
        }
    }
}

/// 录制核心的全局设置界面状态
#[derive(Clone)]
struct FieldState {
    /// 是否覆盖默认值（对应核心的 hasValue）
    enabled: bool,
    /// 当前值；未覆盖时这里放的是默认值，只用于展示
    value: Value,
}

struct SettingsState {
    loaded: bool,
    error: Option<String>,
    fields: std::collections::HashMap<&'static str, FieldState>,
    defaults: std::collections::HashMap<&'static str, Value>,
    template_check: Option<api::TemplateCheck>,
    template_check_error: Option<String>,
    note: Option<String>,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self {
            loaded: false,
            error: None,
            fields: std::collections::HashMap::new(),
            defaults: std::collections::HashMap::new(),
            template_check: None,
            template_check_error: None,
            note: None,
        }
    }
}

/// 单个房间的设置弹窗
struct RoomDialog {
    key: String,
    room_id: i64,
    name: String,
    auto_record: bool,
    fields: std::collections::HashMap<&'static str, FieldState>,
    /// 每个字段「跟随全局」时继承到的值，仅用于展示
    defaults: std::collections::HashMap<&'static str, Value>,
    loaded: bool,
    error: Option<String>,
    note: Option<String>,
}

struct App {
    cfg: Config,
    client: ApiClient,
    launcher: Launcher,
    th: Theme,
    last_theme_check: Instant,
    exe_dir: PathBuf,
    work_dir_str: String,
    rooms: Vec<Room>,
    series: HashMap<String, Series>,
    last_poll: Instant,
    /// 最近一次拉取房间列表失败的原因；成功后清空
    poll_error: Option<String>,
    status: String,
    add_room_input: String,
    show_settings: bool,
    show_logs: bool,
    /// 从核心 API 拿到的真实录播文件目录（连上外部核心时与本地推断可能不同）
    api_workdir: Option<String>,
    logs: Vec<api::LogEntry>,
    elapsed: f64,
    /// 关窗收尾只做一次，避免重复停核心
    shutting_down: bool,
    /// 设置窗口当前页签：0 连接与界面，1 常用录制，2 高级录制
    settings_tab: u8,
    settings: SettingsState,
    /// 房间列表排序：0 默认（添加顺序），1 房间号，2 状态
    sort_mode: u8,
    /// 房间列表筛选：0 全部，1 录制中，2 直播中，3 空闲
    filter: u8,
    search: String,
    show_meta: bool,
    /// 待确认删除的房间：(key, 显示名)
    pending_delete: Option<(String, String)>,
    /// 待确认「全部关闭自动录制」
    confirm_auto_off: bool,
    /// 房间设置弹窗
    room_dialog: Option<RoomDialog>,
    /// 日志级别筛选："" 表示全部
    log_level: String,
}

impl App {
    fn new() -> Self {
        let cfg = Self::load_settings();
        let client = ApiClient::new(cfg.base_url.clone(), None, None);
        let exe_dir = std::env::current_exe().ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let launcher = Launcher::new(cfg.base_url.clone(), api::build_auth_header(&cfg.username, &cfg.password));
        let work_dir_str = cfg.work_dir.clone();
        let th = Theme::new(theme_dark_for(&cfg.theme_mode));
        Self {
            cfg, client, launcher,
            th,
            last_theme_check: Instant::now(),
            exe_dir, work_dir_str,
            rooms: Vec::new(), series: HashMap::new(), poll_error: None,
            last_poll: Instant::now() - Duration::from_secs(10),
            status: String::new(), add_room_input: String::new(),
            show_settings: false, show_logs: false, logs: Vec::new(), api_workdir: None,
            elapsed: 0.0, shutting_down: false,
            settings_tab: 0, settings: SettingsState::default(),
            sort_mode: 0, filter: 0, search: String::new(), show_meta: true,
            pending_delete: None, room_dialog: None, log_level: String::new(),
            confirm_auto_off: false,
        }
    }

    // ---------- 路径 ----------

    fn data_dir(&self) -> PathBuf { self.exe_dir.join("data") }
    fn settings_file(&self) -> PathBuf { self.data_dir().join("gui-settings.json") }
    fn core_config_file(&self) -> PathBuf { self.data_dir().join("config.json") }
    fn cli_log_file(&self) -> PathBuf { self.data_dir().join("cli.log") }
    fn gui_log_file(&self) -> PathBuf { self.data_dir().join("gui.log") }

    /// 把 GUI 自身的错误追加到 data/gui.log（写不进去也不影响运行）
    fn gui_log(&self, msg: &str) {
        use std::io::Write;
        let file = self.gui_log_file();
        let res = std::fs::create_dir_all(self.data_dir())
            .and_then(|_| OpenOptions::new().create(true).append(true).open(&file))
            .and_then(|mut f| writeln!(f, "[{}] {msg}", launcher::now_string()));
        if let Err(e) = res {
            eprintln!("写 {} 失败：{e}", file.display());
        }
    }

    /// 录制文件保存目录（相对路径按程序目录解析）
    fn work_dir(&self) -> PathBuf {
        let raw = self.cfg.work_dir.trim_matches('"').trim();
        if raw.is_empty() { return self.exe_dir.join("录播文件"); }
        let p = PathBuf::from(raw);
        if p.is_absolute() { p } else { self.exe_dir.join(p) }
    }

    fn load_settings() -> Config {
        let exe_dir = std::env::current_exe().ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let file = exe_dir.join("data").join("gui-settings.json");
        std::fs::read_to_string(file)
            .ok()
            .and_then(|s| serde_json::from_str::<Config>(&s).ok())
            .unwrap_or_default()
    }

    fn save_settings(&self) -> Result<(), String> {
        let dir = self.data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}：{e}", dir.display()))?;
        let mut cfg = self.cfg.clone();
        cfg.work_dir = self.work_dir_str.trim_matches('"').trim().to_string();
        let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
        std::fs::write(self.settings_file(), json).map_err(|e| format!("{}：{e}", self.settings_file().display()))
    }

    // ---------- 录制核心 ----------

    /// 切换配色模式（system / light / dark）：立即生效、立即写盘，手动选定后不再被系统覆盖
    fn set_theme_mode(&mut self, mode: &str, ctx: &egui::Context) {
        self.cfg.theme_mode = mode.to_string();
        self.th = Theme::new(theme_dark_for(mode));
        self.last_theme_check = Instant::now();
        apply_style(ctx, &self.th);
        if let Err(e) = self.save_settings() {
            self.gui_log(&format!("保存配色设置失败：{e}"));
        }
        self.status = match mode {
            "light" => "配色已固定为浅色（点左侧刷新图标可改回跟随系统）".into(),
            "dark" => "配色已固定为深色（点左侧刷新图标可改回跟随系统）".into(),
            _ => format!("配色跟随系统（当前{}）", self.th.label()),
        };
    }

    fn bootstrap(&mut self) {
        let cfg_port = port_of(&self.cfg.base_url).unwrap_or(DEFAULT_PORT);
        let cli = launcher::find_cli(&self.exe_dir);
        let config_file = self.core_config_file();
        let work_dir = self.work_dir();
        let log_file = self.cli_log_file();
        match self.launcher.bootstrap(
            self.cfg.auto_launch, cli, cfg_port, &config_file, &work_dir, &log_file,
        ) {
            Ok(port) if port != 0 && port != cfg_port => {
                // 端口被占用，录制核心换了端口
                self.cfg.base_url = format!("http://localhost:{port}");
                self.reconnect();
            }
            Ok(_) => {}
            Err(e) => self.status = e,
        }
    }

    fn reconnect(&mut self) {
        let u = if self.cfg.username.is_empty() { None } else { Some(self.cfg.username.clone()) };
        let p = if self.cfg.password.is_empty() { None } else { Some(self.cfg.password.clone()) };
        self.client = ApiClient::new(self.cfg.base_url.clone(), u, p);
        let auth = api::build_auth_header(&self.cfg.username, &self.cfg.password);
        self.launcher.set_endpoint(&self.cfg.base_url, auth);
        self.status = "已重连".into();
        self.last_poll = Instant::now() - Duration::from_secs(10);
        // 换了核心，之前读到的设置作废
        self.settings = SettingsState::default();
    }

    // ---------- 录制设置 ----------

    fn load_recording_settings(&mut self) {
        let cfg = match self.client.get_global_config() {
            Ok(v) => v,
            Err(e) => {
                self.settings.error = Some(format!("读取录制设置失败：{e}"));
                self.settings.loaded = false;
                return;
            }
        };
        let defaults = self.client.get_default_config().unwrap_or(Value::Null);

        let mut fields = std::collections::HashMap::new();
        let mut default_map = std::collections::HashMap::new();
        for f in config::FIELDS {
            let (enabled, value) = config::read_field(&cfg, f);
            let default = config::read_default(&defaults, f);
            // 没覆盖时直接拿默认值做初始值：既用于展示，用户勾上「覆盖」后也从默认值开始改
            let value = if enabled && !value.is_null() { value } else { default.clone() };
            fields.insert(f.key, FieldState { enabled, value });
            default_map.insert(f.default_key, default);
        }
        self.settings.fields = fields;
        self.settings.defaults = default_map;
        self.settings.loaded = true;
        self.settings.error = None;
        self.settings.note = None;
    }

    fn save_recording_settings(&mut self) {
        let mut items = Vec::new();
        for f in config::FIELDS {
            if let Some(st) = self.settings.fields.get(f.key) {
                items.push((f.key.to_string(), st.enabled, st.value.clone()));
            }
        }
        if items.is_empty() {
            self.settings.note = Some("还没有读到设置，先点「重新读取」".into());
            return;
        }
        let body = config::build_patch(&items);
        match self.client.set_global_config(&body) {
            Ok(_) => {
                self.load_recording_settings();
                self.settings.note = Some("已保存，录制核心立即生效".into());
                self.last_poll = Instant::now() - Duration::from_secs(10);
            }
            Err(e) => self.settings.note = Some(format!("保存失败：{e}")),
        }
    }

    // ---------- 房间设置 ----------

    fn open_room_settings(&mut self, room: &Room) {
        self.room_dialog = Some(RoomDialog {
            key: room.key(),
            room_id: room.room_id,
            name: room.display_name().to_string(),
            auto_record: room.auto_record,
            fields: std::collections::HashMap::new(),
            defaults: std::collections::HashMap::new(),
            loaded: false,
            error: None,
            note: None,
        });
        self.load_room_settings();
    }

    fn load_room_settings(&mut self) {
        let Some(room_id) = self.room_dialog.as_ref().map(|d| d.room_id) else { return };
        let cfg = self.client.get_room_config(room_id);
        let global = self.client.get_global_config().unwrap_or(Value::Null);
        let defaults_raw = self.client.get_default_config().unwrap_or(Value::Null);

        let Some(dialog) = self.room_dialog.as_mut() else { return };
        let cfg = match cfg {
            Ok(v) => v,
            Err(e) => {
                dialog.error = Some(format!("读取房间设置失败：{e}"));
                dialog.loaded = false;
                return;
            }
        };

        let mut fields = HashMap::new();
        let mut defaults = HashMap::new();
        for field in config::room_fields() {
            let (enabled, value) = config::read_field(&cfg, field);
            let inherited = config::effective_global(&global, &defaults_raw, field);
            let value = if enabled && !value.is_null() { value } else { inherited.clone() };
            fields.insert(field.key, FieldState { enabled, value });
            defaults.insert(field.key, inherited);
        }
        dialog.auto_record = cfg
            .get("autoRecord")
            .and_then(Value::as_bool)
            .unwrap_or(dialog.auto_record);
        dialog.fields = fields;
        dialog.defaults = defaults;
        dialog.loaded = true;
        dialog.error = None;
    }

    fn save_room_settings(&mut self) {
        let Some(dialog) = self.room_dialog.as_ref() else { return };
        let mut items = Vec::new();
        for field in config::room_fields() {
            if let Some(state) = dialog.fields.get(field.key) {
                items.push((field.key.to_string(), state.enabled, state.value.clone()));
            }
        }
        if items.is_empty() {
            if let Some(dialog) = self.room_dialog.as_mut() {
                dialog.note = Some("还没读到设置".into());
            }
            return;
        }
        let mut body = config::build_patch(&items);
        if let Value::Object(map) = &mut body {
            map.insert("autoRecord".to_string(), Value::Bool(dialog.auto_record));
        }
        let room_id = dialog.room_id;
        match self.client.set_room_config(room_id, &body) {
            Ok(_) => {
                self.load_room_settings();
                if let Some(dialog) = self.room_dialog.as_mut() {
                    dialog.note = Some("已保存，立即生效".into());
                }
                self.last_poll = Instant::now() - Duration::from_secs(10);
            }
            Err(e) => {
                if let Some(dialog) = self.room_dialog.as_mut() {
                    dialog.note = Some(format!("保存失败：{e}"));
                }
            }
        }
    }

    // ---------- 房间列表 ----------

    /// 从「纯数字 / 直播间链接 / 带 room_id 参数的链接」里取出房间号
    fn parse_room_input(raw: &str) -> Result<i64, String> {
        let s = raw.trim();
        if s.is_empty() {
            return Err("请输入房间号或直播间链接".into());
        }
        if let Ok(v) = s.parse::<i64>() {
            if v > 0 {
                return Ok(v);
            }
        }
        let lower = s.to_ascii_lowercase();
        if lower.contains("space.bilibili.com") {
            return Err("这是主播主页链接，请填直播间链接或房间号".into());
        }
        for marker in ["live.bilibili.com/", "room_id=", "roomid="] {
            if let Some(pos) = lower.find(marker) {
                let rest = &s[pos + marker.len()..];
                // 先看路径段：/12345、/blanc/12345、/h5/12345（h5 这种带数字的前缀不能直接取）
                let path = rest.split(['?', '#']).next().unwrap_or(rest);
                for seg in path.split('/') {
                    if !seg.is_empty() && seg.chars().all(|c| c.is_ascii_digit()) {
                        if let Ok(v) = seg.parse::<i64>() {
                            if v > 0 {
                                return Ok(v);
                            }
                        }
                    }
                }
                // 再看 ?room_id=12345 这类参数
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(v) = digits.parse::<i64>() {
                    if v > 0 {
                        return Ok(v);
                    }
                }
            }
        }
        Err("没认出房间号：支持纯数字、https://live.bilibili.com/12345 这类链接".into())
    }

    fn visible_rooms(&self) -> Vec<Room> {
        let query = self.search.trim().to_lowercase();
        let mut list: Vec<Room> = self
            .rooms
            .iter()
            .filter(|r| {
                match self.filter {
                    1 if !r.recording => return false,
                    2 if !r.streaming => return false,
                    3 if r.recording || r.streaming => return false,
                    _ => {}
                }
                if query.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {}",
                    r.name.as_deref().unwrap_or(""),
                    r.title.as_deref().unwrap_or(""),
                    r.room_id,
                    r.short_id
                )
                .to_lowercase();
                haystack.contains(&query)
            })
            .cloned()
            .collect();

        match self.sort_mode {
            1 => list.sort_by_key(|r| r.room_id),
            2 => list.sort_by_key(|r| (if r.recording { 0 } else if r.streaming { 1 } else { 2 }, r.room_id)),
            _ => {}
        }
        list
    }

    fn batch(&mut self, action: &str) {
        let rooms = self.rooms.clone();
        if rooms.is_empty() {
            self.status = "还没有房间".into();
            return;
        }
        let (mut ok, mut fail) = (0usize, 0usize);
        for room in &rooms {
            let key = room.key();
            let res = match action {
                "refresh_all" => self.client.refresh(&key),
                "start_all" => {
                    if room.recording { Ok(()) } else { self.client.start(&key) }
                }
                "stop_all" => {
                    if room.recording { self.client.stop(&key) } else { Ok(()) }
                }
                "auto_on" => self.client.set_auto_record(room.room_id, true),
                "auto_off" => self.client.set_auto_record(room.room_id, false),
                _ => Ok(()),
            };
            match res {
                Ok(()) => ok += 1,
                Err(_) => fail += 1,
            }
        }
        let label = match action {
            "refresh_all" => "刷新全部",
            "start_all" => "全部开始",
            "stop_all" => "全部停止",
            "auto_on" => "全部开启自动录制",
            "auto_off" => "全部关闭自动录制",
            _ => action,
        };
        self.status = if fail == 0 {
            format!("{label}：{ok} 个房间")
        } else {
            format!("{label}：成功 {ok}，失败 {fail}")
        };
        self.last_poll = Instant::now() - Duration::from_secs(10);
    }

    fn poll(&mut self) {
        match self.client.get_rooms() {
            Ok(rooms) => {
                if self.poll_error.is_some() { self.poll_error = None; }
                self.rooms = rooms;
                for r in &self.rooms {
                    let s = self.series.entry(r.key()).or_insert_with(|| Series::new(self.cfg.max_points));
                    if r.recording {
                        s.push(Sample {
                            time: self.elapsed,
                            mbps: r.io_stats.network_mbps,
                            disk_mbps: r.io_stats.disk_mbps,
                        });
                    } else {
                        s.clear();
                    }
                }
                let keys: Vec<String> = self.series.keys().cloned().collect();
                for k in keys {
                    if !self.rooms.iter().any(|r| r.key() == k) { self.series.remove(&k); }
                }
            }
            Err(e) => {
                self.rooms.clear();
                // 同一个错误只记一次，避免日志刷屏
                if self.poll_error.as_deref() != Some(e.as_str()) {
                    self.gui_log(&format!("拉取房间列表失败：{e}"));
                }
                self.poll_error = Some(e);
            }
        }
        // 首次连通后探测核心的工作目录；探测不到说明连的是旧版核心，明确警告而不是默默找错文件
        if self.api_workdir.is_none() && !self.rooms.is_empty() {
            match self.client.get_workdir() {
                Ok(wd) if !wd.trim().is_empty() => {
                    self.api_workdir = Some(wd);
                    self.gui_log(&format!("录制核心工作目录：{}", self.api_workdir.as_deref().unwrap_or("")));
                }
                _ => {
                    let warn = "连接的录制核心是旧版本（没有工作目录接口）——「播放」可能找不到正在录的文件。请关闭它并重启本程序以使用自带核心。";
                    if self.poll_error.as_deref() != Some(warn) {
                        self.gui_log(warn);
                    }
                    self.poll_error = Some(warn.to_string());
                }
            }
        }
        if self.show_logs {
            if let Ok(logs) = self.client.fetch_logs() { self.logs = logs; }
        }
    }

    fn act(&mut self, key: &str, action: &str) {
        let result = match action {
            "start" => self.client.start(key),
            "stop" => self.client.stop(key),
            "split" => self.client.split(key),
            "refresh" => self.client.refresh(key),
            "delete" => self.client.delete(key),
            _ => Ok(()),
        };
        let label = match action {
            "start" => "开始录制", "stop" => "停止录制", "split" => "切片",
            "refresh" => "刷新", "delete" => "删除房间", _ => action,
        };
        self.status = match result {
            Ok(()) => format!("{label}成功"),
            Err(e) => format!("{label}失败：{e}"),
        };
        self.last_poll = Instant::now() - Duration::from_secs(10);
    }

    fn ma_last(&self, s: &Series, n: usize) -> f64 {
        s.last_n_avg(n)
    }

    // ---------- 播放正在录制的文件 ----------

    /// 在保存目录里找该房间正在写入的 FLV（30 秒内有改动）；没有则取最新的一个
    fn find_recording_file(&self, room: &Room) -> Option<PathBuf> {
        let root = self.api_workdir.as_deref()
            .map(|s| s.trim_matches('"').trim().to_string())
            .filter(|s| !s.is_empty())
            .and_then(|s| { let p = PathBuf::from(&s); if p.is_dir() { Some(p) } else { None } })
            .unwrap_or_else(|| self.work_dir());
        let prefixes = [format!("{}-", room.room_id), format!("{}-", room.short_id)];
        let exact = [room.room_id.to_string(), room.short_id.to_string()];
        let now = std::time::SystemTime::now();
        let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        for top in std::fs::read_dir(&root).ok()?.flatten() {
            let path = top.path();
            if !path.is_dir() { continue; }
            let name = top.file_name().to_string_lossy().to_string();
            if !(prefixes.iter().any(|p| name.starts_with(p)) || exact.contains(&name)) { continue; }
            for entry in std::fs::read_dir(&path).ok()?.flatten() {
                let f = entry.path();
                if f.extension().map(|e| e.eq_ignore_ascii_case("flv")).unwrap_or(false) {
                    if let Ok(meta) = entry.metadata() {
                        if let Ok(mtime) = meta.modified() { found.push((mtime, f)); }
                    }
                }
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0));
        found.iter()
            .find(|(mtime, _)| now.duration_since(*mtime).map(|d| d.as_secs() < 30).unwrap_or(false))
            .or_else(|| found.first())
            .map(|(_, p)| p.clone())
    }

    fn play_current(&mut self, room: &Room) {
        // 每次点播放前刷新一次真实工作目录（本地缓存失效也无妨，localhost 调用很快）
        if let Ok(wd) = self.client.get_workdir() {
            if !wd.trim().is_empty() { self.api_workdir = Some(wd); }
        }
        match self.find_recording_file(room) {
            Some(path) => {
                let shown = path.display().to_string();
                let title = format!("{} · 正在录制", room.display_name());
                let choice = self.resolve_player();
                match launcher::launch_player(&choice, &path, &title, self.cfg.player_geometry) {
                    Ok(Some(pid)) => {
                        // 后台盯窗口：播放器退出时记住最后一次的大小/位置
                        launcher::watch_player_geometry(pid, self.settings_file());
                        self.status = format!("正在播放：{shown}");
                    }
                    Ok(None) => self.status = format!("正在播放：{shown}"),
                    Err(e) => self.status = e,
                }
            }
            None => {
                let root = self.api_workdir.clone().unwrap_or_else(|| self.work_dir().display().to_string());
                self.status = format!("保存目录里没有房间 {} 的录制文件：{}", room.room_id, root);
            }
        }
    }

    /// 播放器解析顺序：设置里填的路径 → 程序同目录的 ffplay.exe → 系统默认关联
    fn resolve_player(&self) -> launcher::PlayerChoice {
        let p = self.cfg.player_path.trim_matches('"').trim();
        if !p.is_empty() {
            let path = PathBuf::from(p);
            if path.is_file() {
                return launcher::PlayerChoice::for_path(path);
            }
        }
        let local = self.exe_dir.join("ffplay.exe");
        if local.is_file() {
            return launcher::PlayerChoice::Ffplay(local);
        }
        launcher::PlayerChoice::System
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        self.elapsed += ctx.input(|i| i.unstable_dt as f64);

        // 关窗前收尾：停掉录制（让 FLV 正常写完）并结束自己拉起的录制核心。
        // eframe 在部分平台是直接 exit(0) 退出，不会走 Drop，所以必须在这里做，
        // 否则每次关窗都会留下一个没有界面的核心进程继续跑。
        if !self.shutting_down && ctx.input(|i| i.viewport().close_requested()) {
            if self.cfg.minimize_on_close {
                // 只收窗不收工：录制核心继续跑，任务栏点回来就能看到
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                self.status = "已最小化到任务栏，录制继续".into();
            } else {
                self.shutting_down = true;
                self.gui_log("窗口关闭：停止录制核心并保存设置");
                self.launcher.stop();
                if let Err(e) = self.save_settings() {
                    self.gui_log(&format!("关闭时保存设置失败：{e}"));
                }
            }
        }
        // 已经在收尾了，不再拉取房间列表、不再画界面
        if self.shutting_down {
            return;
        }

        // 第一次打开录制设置页时读一遍核心配置
        if self.show_settings
            && self.settings_tab > 0
            && !self.settings.loaded
            && self.settings.error.is_none()
        {
            self.load_recording_settings();
        }

        // 只有「跟随系统」时才每 5 秒检查系统主题；手动选过深色/浅色就不再被覆盖
        if follows_system(&self.cfg.theme_mode)
            && self.last_theme_check.elapsed() > Duration::from_secs(5)
        {
            self.last_theme_check = now;
            let sys_dark = read_system_dark();
            if sys_dark != self.th.dark {
                self.th = Theme::new(sys_dark);
                apply_style(ctx, &self.th);
            }
        }

        // 录制核心：首次检查 → 自动拉起 → 等待就绪
        if self.launcher.state == launcher::CoreState::Pending { self.bootstrap(); }
        self.launcher.tick();

        let dt = now.duration_since(self.last_poll).as_millis() as u64;
        if dt >= self.cfg.poll_ms {
            self.last_poll = now;
            self.poll();
        }

        let (core_text, core_color) = match self.launcher.state {
            launcher::CoreState::Ready => (self.launcher.state_text(), self.th.ok),
            launcher::CoreState::Starting | launcher::CoreState::Pending => (self.launcher.state_text(), self.th.warn),
            _ => (self.launcher.state_text(), self.th.bad),
        };
        let status = self.status.clone();
        let rooms_len = self.rooms.len();

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("录播姬");
                ui.separator();
                ui.colored_label(core_color, &core_text);
                if rooms_len > 0 { ui.label(format!("{rooms_len} 个房间")); }
                if !status.is_empty() {
                    ui.separator();
                    ui.label(weak_text(&self.th, &status));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("退出").on_hover_text("停止录制并退出程序").clicked() {
                        self.shutting_down = true;
                        self.gui_log("用户点击退出：停止录制核心并保存设置");
                        self.launcher.stop();
                        if let Err(e) = self.save_settings() {
                            self.gui_log(&format!("退出时保存设置失败：{e}"));
                        }
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("设置").clicked() { self.show_settings ^= true; }
                    if ui.button("日志").clicked() {
                        self.show_logs ^= true;
                        if self.show_logs {
                            if let Ok(logs) = self.client.fetch_logs() { self.logs = logs; }
                        }
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let (is_auto, is_light, is_dark) = (
                            self.cfg.theme_mode == "system",
                            self.cfg.theme_mode == "light",
                            self.cfg.theme_mode == "dark",
                        );
                        if ui.selectable_label(is_auto, "🔄")
                            .on_hover_text("跟随系统：系统换深浅色，界面跟着换")
                            .clicked()
                        {
                            self.set_theme_mode("system", ctx);
                        }
                        if ui.selectable_label(is_light, "☀")
                            .on_hover_text("固定浅色（不再跟随系统）")
                            .clicked()
                        {
                            self.set_theme_mode("light", ctx);
                        }
                        if ui.selectable_label(is_dark, "🌙")
                            .on_hover_text("固定深色（不再跟随系统）")
                            .clicked()
                        {
                            self.set_theme_mode("dark", ctx);
                        }
                    });
                });
            });
        });

        if self.show_settings { self.render_settings(ctx); }
        if self.show_logs { self.render_logs(ctx); }
        if self.room_dialog.is_some() { self.render_room_dialog(ctx); }
        self.render_confirm_dialogs(ctx);

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("添加房间:");
                let input = ui.add(
                    egui::TextEdit::singleline(&mut self.add_room_input)
                        .hint_text("房间号或直播间链接")
                        .desired_width(210.0),
                );
                let submitted = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("添加").clicked() || submitted {
                    match Self::parse_room_input(&self.add_room_input) {
                        Ok(id) => match self.client.add_room(id, true) {
                            Ok(()) => {
                                self.status = format!("已添加房间 {id}");
                                self.add_room_input.clear();
                            }
                            Err(e) => self.status = format!("添加失败：{e}"),
                        },
                        Err(e) => self.status = e,
                    }
                    self.last_poll = Instant::now() - Duration::from_secs(10);
                }

                ui.separator();
                ui.label("搜索");
                ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text("标题 / 主播 / 房间号")
                        .desired_width(170.0),
                );
                egui::ComboBox::from_id_salt("sort_mode")
                    .selected_text(match self.sort_mode { 1 => "按房间号", 2 => "按状态", _ => "默认顺序" })
                    .width(96.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.sort_mode, 0, "默认顺序");
                        ui.selectable_value(&mut self.sort_mode, 1, "按房间号");
                        ui.selectable_value(&mut self.sort_mode, 2, "按状态");
                    });
                egui::ComboBox::from_id_salt("filter_mode")
                    .selected_text(match self.filter { 1 => "录制中", 2 => "直播中", 3 => "空闲", _ => "全部" })
                    .width(80.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.filter, 0, "全部");
                        ui.selectable_value(&mut self.filter, 1, "录制中");
                        ui.selectable_value(&mut self.filter, 2, "直播中");
                        ui.selectable_value(&mut self.filter, 3, "空闲");
                    });
                ui.checkbox(&mut self.show_meta, "显示标题与分区");
            });
            ui.horizontal(|ui| {
                if ui.small_button("刷新全部").clicked() { self.batch("refresh_all"); }
                if ui.small_button("全部开始").clicked() { self.batch("start_all"); }
                if ui.small_button("全部停止").clicked() { self.batch("stop_all"); }
                if ui.small_button("自动录制全开").clicked() { self.batch("auto_on"); }
                if ui.small_button("自动录制全关").clicked() { self.confirm_auto_off = true; }
                let shown = self.visible_rooms().len();
                ui.label(weak_text(&self.th, &format!("显示 {shown} / 共 {}", self.rooms.len())));
            });
            ui.separator();

            egui::ScrollArea::vertical().show(ui, |ui| {
                let rooms = self.visible_rooms();
                // 自适应网格：按可用宽度决定列数（每格最小 360px，最多 4 列）。
                // 用 Grid 而不是手动 horizontal 排布，保证同行卡片顶部对齐。
                let avail = ui.available_width();
                let gap = 10.0;
                let min_card = 360.0;
                let cols = ((avail / min_card).floor() as usize).clamp(1, 4);
                let col_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).max(240.0);
                egui::Grid::new("room_grid")
                    .num_columns(cols)
                    .min_col_width(col_w)
                    .spacing(egui::vec2(gap, 6.0))
                    .show(ui, |ui| {
                        for (i, room) in rooms.iter().enumerate() {
                            ui.allocate_ui_with_layout(
                                egui::vec2(col_w, 0.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    // 内容最小宽度不许超过格子宽度，否则整列被撑爆、卡片溢出屏幕
                                    ui.set_min_width(col_w);
                                    ui.set_max_width(col_w);
                                    self.render_room_card(ui, room);
                                },
                            );
                            if (i + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                        ui.end_row();
                    });
                if rooms.is_empty() {
                    if !self.rooms.is_empty() {
                        ui.add_space(12.0);
                        ui.label(weak_text(&self.th, "没有符合搜索/筛选条件的房间。"));
                    } else {
                        self.render_empty_hint(ui);
                    }
                }
            });
        });

        ctx.request_repaint_after(Duration::from_millis(300));
    }
}

/// 富文本小工具：弱化文字
fn weak_text(th: &Theme, s: &str) -> egui::RichText {
    egui::RichText::new(s.to_string()).color(th.muted)
}

/// 有限数值保留 n 位小数；NaN / Infinity 显示为 "—"
fn fmt_finite(x: f64, digits: usize) -> String {
    if x.is_finite() { format!("{x:.digits$}") } else { "—".to_string() }
}

/// 日志时间只显示时分秒（核心给的是完整 ISO 时间）
fn short_time(ts: &str) -> String {
    if ts.is_empty() {
        return String::new();
    }
    let part = ts.split('T').nth(1).or_else(|| ts.split(' ').nth(1)).unwrap_or(ts);
    part.chars().take(8).collect()
}

impl App {
    fn render_empty_hint(&mut self, ui: &mut egui::Ui) {
        use launcher::CoreState;
        let data_dir = self.data_dir();
        let can_retry = matches!(self.launcher.state, CoreState::NotFound(_) | CoreState::Failed(_));
        ui.add_space(12.0);
        match &self.launcher.state {
            CoreState::NotFound(msg) | CoreState::Failed(msg) => {
                ui.colored_label(self.th.bad, msg);
                ui.label(weak_text(&self.th, &format!("录制核心会读取：{}", self.core_config_file().display())));
                ui.label(weak_text(&self.th, &format!("录制文件保存到：{}", self.work_dir().display())));
                if self.launcher.log_path.is_some() {
                    ui.label(weak_text(&self.th, &format!("运行日志：{}", self.cli_log_file().display())));
                }
            }
            CoreState::Disabled => {
                ui.label("未连接录制核心。到「设置」里开启自动启动，或手动运行 CLI：");
                ui.label(egui::RichText::new(format!(
                    "BililiveRecorder.Cli run --bind {} <工作目录>",
                    port_of(&self.cfg.base_url).unwrap_or(DEFAULT_PORT)
                )).monospace().small());
            }
            _ => {
                if let Some(e) = &self.poll_error {
                    ui.colored_label(self.th.bad, format!("拉取房间列表失败：{e}"));
                    ui.label(weak_text(&self.th, &format!("详见 {}", self.gui_log_file().display())));
                } else {
                    ui.label("还没有房间，在上方输入房间号后点「添加」。");
                }
            }
        }
        if can_retry {
            ui.horizontal(|ui| {
                if ui.button("重试").clicked() { self.launcher.reset(); }
                if ui.button("打开数据目录").clicked() {
                    let _ = std::fs::create_dir_all(&data_dir);
                    match launcher::open_with_default(&data_dir) {
                        Ok(()) => self.status = format!("已打开 {}", data_dir.display()),
                        Err(e) => self.status = e,
                    }
                }
            });
        }
    }

    fn render_room_card(&mut self, ui: &mut egui::Ui, room: &Room) {
        let key = room.key();
        let card = egui::Frame::new()
            .fill(self.th.card)
            .stroke(egui::Stroke::new(0.5, self.th.line))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .shadow(self.th.card_shadow);

        card.show(ui, |ui| {
            // 标题行：名字 + 状态胶囊 + 播放 + 更多菜单
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new(room.display_name()).size(15.0).strong().color(self.th.text));
                self.status_pill(ui, room);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button("…", |ui| {
                        if ui.button("房间设置…").clicked() {
                            let r = room.clone();
                            self.open_room_settings(&r);
                            ui.close_menu();
                        }
                        if ui.button("打开直播间").clicked() {
                            let url = format!("https://live.bilibili.com/{}", room.room_id);
                            match launcher::open_url(&url) {
                                Ok(()) => self.status = format!("已打开 {url}"),
                                Err(e) => self.status = e,
                            }
                            ui.close_menu();
                        }
                        if ui.button("复制房间号").clicked() {
                            ui.ctx().copy_text(room.room_id.to_string());
                            self.status = "已复制房间号".into();
                            ui.close_menu();
                        }
                        if ui.button("复制标题").clicked() {
                            ui.ctx().copy_text(room.display_title().to_string());
                            self.status = "已复制标题".into();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("刷新房间信息").clicked() { self.act(&key, "refresh"); ui.close_menu(); }
                        if ui.button("切片").clicked() { self.act(&key, "split"); ui.close_menu(); }
                        ui.separator();
                        if ui.button(egui::RichText::new("删除房间").color(self.th.bad)).clicked() {
                            self.pending_delete = Some((key.clone(), format!("{}({})", room.display_name(), room.room_id)));
                            ui.close_menu();
                        }
                    });
                    if ui.add_enabled(room.recording, egui::Button::new("⏵ 播放")).clicked() {
                        let r = room.clone();
                        self.play_current(&r);
                    }
                });
            });
            if self.show_meta {
                ui.label(egui::RichText::new(room.display_title()).small().color(self.th.muted));
                ui.label(egui::RichText::new(format!("{} · 房间 {}", room.display_area(), room.room_id)).small().color(self.th.muted));
            } else {
                ui.label(egui::RichText::new(format!("房间 {}", room.room_id)).small().color(self.th.muted));
            }

            // 码率行：大数字 + 单位，右侧录制控制
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let mbps = room.io_stats.network_mbps;
                ui.add(egui::Label::new(
                    egui::RichText::new(if mbps.is_finite() { format!("{mbps:.2}") } else { "—".to_string() })
                        .size(22.0).strong().color(if room.recording { self.th.up_soft } else { self.th.muted }),
                ));
                ui.label(egui::RichText::new("Mbps").small().color(self.th.muted));
                ui.label(egui::RichText::new(format!("写入 {:.2} MB/s", room.io_stats.disk_mbps)).small().color(self.th.muted));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if room.recording {
                        if ui.small_button("停止录制").clicked() { self.act(&key, "stop"); }
                    } else if ui.small_button("开始录制").clicked() { self.act(&key, "start"); }
                });
            });

            // 录制中：码率折线（面积填充 + MA 均线）
            if room.recording {
                let s = self.series.get(&key).cloned().unwrap_or_else(|| Series::new(self.cfg.max_points));
                let plot_id = egui::Id::new(format!("spark_{}", key));
                let plot = Plot::new(plot_id)
                    .height(56.0)
                    .show_axes(false)
                    .show_grid(false)
                    .allow_zoom(false)
                    .allow_drag(false)
                    .allow_scroll(false);
                let response = plot.show(ui, |plot_ui| {
                    let area = s.area_points();
                    if !area.is_empty() {
                        plot_ui.polygon(
                            Polygon::new("面积", area)
                                .fill_color(self.th.area)
                                .stroke(egui::Stroke::NONE),
                        );
                    }
                    plot_ui.line(Line::new("码率", s.points()).color(self.th.up).width(1.8_f32));
                    if s.len() >= self.cfg.ma_long {
                        plot_ui.line(Line::new(format!("MA{}", self.cfg.ma_short), s.ma(self.cfg.ma_short)).color(self.th.short).width(1.2_f32));
                        plot_ui.line(Line::new(format!("MA{}", self.cfg.ma_long), s.ma(self.cfg.ma_long)).color(self.th.long).width(1.2_f32));
                    }
                }).response;
                let (avg, max, _min) = s.stats();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("━ 码率").small().color(self.th.up));
                    ui.label(egui::RichText::new(format!("╌ MA{}", self.cfg.ma_long)).small().color(self.th.long));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(egui::RichText::new(format!(
                            "均值 {:.2} · 峰值 {:.2} · 速度比 {}",
                            avg, max, fmt_finite(room.recording_stats.duration_ratio, 2),
                        )).small().color(self.th.muted));
                    });
                });
                if response.hovered() {
                    let tip_pos = response.hover_pos().unwrap_or(response.rect.center());
                    let (short, long) = (self.cfg.ma_short, self.cfg.ma_long);
                    let (ma_s, ma_l) = (self.ma_last(&s, short), self.ma_last(&s, long));
                    egui::show_tooltip_at(ui.ctx(), ui.layer_id(), plot_id.with("tip"), tip_pos, |ui| {
                        ui.label(egui::RichText::new("码率详情").strong());
                        ui.label(format!("当前 {:.2} Mbps", room.io_stats.network_mbps));
                        ui.label(format!("均值 {:.2} / 峰值 {:.2} / 谷值 {:.2}", avg, max, _min));
                        ui.colored_label(self.th.short, format!("MA{short} {ma_s:.2}"));
                        ui.colored_label(self.th.long, format!("MA{long} {ma_l:.2}"));
                        ui.label(format!("写入 {:.2} MB/s · 总写入 {:.1} MB",
                            room.io_stats.disk_mbps, room.recording_stats.total_output_bytes as f64 / 1048576.0));
                    });
                }
            }
        });
    }

    /// 状态胶囊：录制中 / 直播中 / 空闲
    fn status_pill(&self, ui: &mut egui::Ui, room: &Room) {
        let (text, color) = if room.recording {
            ("● 录制中", self.th.up)
        } else if room.streaming {
            ("○ 直播中", self.th.warn)
        } else {
            ("空闲", self.th.muted)
        };
        // 文字用主题主色保证对比度，彩色只留在描边上
        let text_color = if room.recording || room.streaming { self.th.text } else { self.th.text };
        egui::Frame::new()
            .fill(self.th.pill)
            .stroke(egui::Stroke::new(0.5, color.gamma_multiply(0.5)))
            .corner_radius(99.0)
            .inner_margin(egui::Margin::symmetric(8, 2))
            .show(ui, |ui| {
                ui.colored_label(text_color, egui::RichText::new(text).size(11.0).strong());
            });
    }

    fn render_settings(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        let work_dir = self.work_dir();
        let data_dir = self.data_dir();
        egui::Window::new("设置")
            .open(&mut open)
            .resizable(true)
            .default_size(egui::vec2(760.0, 620.0))
            .min_width(620.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.settings_tab, 0, "连接与界面");
                    ui.selectable_value(&mut self.settings_tab, 1, "常用录制");
                    ui.selectable_value(&mut self.settings_tab, 2, "高级录制");
                });
                ui.separator();

                egui::ScrollArea::vertical()
                    .max_height(540.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.settings_tab {
                            1 => self.render_recording_settings(ui, false),
                            2 => self.render_recording_settings(ui, true),
                            _ => {
                                ui.label("连接");
                                ui.label("API 地址");
                                ui.text_edit_singleline(&mut self.cfg.base_url);
                                ui.horizontal(|ui| {
                                    ui.label("用户名");
                                    ui.text_edit_singleline(&mut self.cfg.username);
                                    ui.label("密码");
                                    ui.add(egui::TextEdit::singleline(&mut self.cfg.password).password(true));
                                });

                                ui.separator();
                                ui.label("界面配色");
                                ui.horizontal(|ui| {
                                    let mut mode = if self.cfg.theme_mode == "dark" || self.cfg.theme_mode == "light" {
                                        self.cfg.theme_mode.clone()
                                    } else { "system".to_string() };
                                    let mut changed = false;
                                    for (val, text) in [("system", "跟随系统"), ("dark", "深色"), ("light", "浅色")] {
                                        if ui.radio_value(&mut mode, val.to_string(), text).changed() { changed = true; }
                                    }
                                    if changed {
                                        self.cfg.theme_mode = mode;
                                        self.th = Theme::new(theme_dark_for(&self.cfg.theme_mode));
                                        apply_style(ctx, &self.th);
                                        if let Err(e) = self.save_settings() {
                                            self.gui_log(&format!("保存配色设置失败：{e}"));
                                        }
                                    }
                                });

                                ui.separator();
                                ui.label("录制核心");
                                ui.checkbox(&mut self.cfg.auto_launch, "连不上时自动启动 cli 文件夹里的录制核心");
                                ui.checkbox(
                                    &mut self.cfg.minimize_on_close,
                                    "点关闭按钮时最小化，录制继续（从任务栏点回来）",
                                );
                                ui.label("录制文件保存目录（修改保存后自动重启录制核心）");
                                ui.horizontal(|ui| {
                                    ui.text_edit_singleline(&mut self.work_dir_str);
                                    if ui.small_button("浏览…").clicked() {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            self.work_dir_str = dir.display().to_string();
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.small_button("打开保存目录").clicked() {
                                        let _ = std::fs::create_dir_all(&work_dir);
                                        match launcher::open_with_default(&work_dir) {
                                            Ok(()) => self.status = format!("已打开 {}", work_dir.display()),
                                            Err(e) => self.status = e,
                                        }
                                    }
                                    if ui.small_button("打开数据目录").clicked() {
                                        let _ = std::fs::create_dir_all(&data_dir);
                                        match launcher::open_with_default(&data_dir) {
                                            Ok(()) => self.status = format!("已打开 {}", data_dir.display()),
                                            Err(e) => self.status = e,
                                        }
                                    }
                                    if self.launcher.pid().is_some() && ui.small_button("重启录制核心").clicked() {
                                        self.launcher.stop();
                                        self.launcher.reset();
                                    }
                                });

                                ui.separator();
                                ui.label("折线图");
                                ui.label("轮询间隔（毫秒）");
                                ui.add(egui::Slider::new(&mut self.cfg.poll_ms, 500..=10000));
                                ui.label("折线图最大点数");
                                ui.add(egui::Slider::new(&mut self.cfg.max_points, 30..=600));
                                ui.horizontal(|ui| {
                                    ui.label("短期均线");
                                    ui.add(egui::DragValue::new(&mut self.cfg.ma_short).range(2..=30));
                                    ui.label("长期均线");
                                    ui.add(egui::DragValue::new(&mut self.cfg.ma_long).range(3..=60));
                                });

                                ui.separator();
                                ui.label("播放");
                                ui.label("播放器程序路径（ffplay/mpv/PotPlayer 等，留空用系统默认；ffplay 可直接看正在写的文件）");
                                ui.text_edit_singleline(&mut self.cfg.player_path);

                                ui.separator();
                                if ui.button("保存并重连").clicked() {
                                    let old_wd = self.cfg.work_dir.clone();
                                    self.cfg.work_dir = self.work_dir_str.trim_matches('"').trim().to_string();
                                    let work_dir_changed = old_wd != self.cfg.work_dir;
                                    match self.save_settings() {
                                        Ok(()) => {
                                            // 目录变了就重启核心，让新目录立即生效（核心是 GUI 拉起时才传目录）
                                            if work_dir_changed && self.launcher.pid().is_some() {
                                                self.launcher.stop();
                                                self.launcher.reset();
                                                self.status = "工作目录已更改，录制核心正在重启…".into();
                                            }
                                            self.reconnect();
                                        }
                                        Err(e) => self.status = e,
                                    }
                                }
                            }
                        }
                    });
            });
        self.show_settings = open;
    }

    /// 录制核心的全局设置。advanced=true 时只显示网络/时序/脚本这几组。
    fn render_recording_settings(&mut self, ui: &mut egui::Ui, advanced: bool) {
        let mut save = false;
        {
            let App { settings, client, th, .. } = self;

            if let Some(err) = &settings.error {
                ui.colored_label(th.bad, err);
                if ui.button("重新读取").clicked() {
                    settings.error = None;
                    settings.loaded = false;
                }
                return;
            }
            if !settings.loaded {
                ui.label("正在读取录制设置…");
                return;
            }

            let groups: &[&str] = if advanced {
                &["网络", "时序（高级）", "脚本（高级）"]
            } else {
                &["录制", "弹幕", "文件与命名", "通知与集成"]
            };

            for group in groups {
                egui::CollapsingHeader::new(*group)
                    .default_open(true)
                    .show(ui, |ui| {
                        for field in config::FIELDS.iter().filter(|f| f.group == *group) {
                            let Some(state) = settings.fields.get_mut(field.key) else { continue };
                            let default = settings
                                .defaults
                                .get(field.default_key)
                                .cloned()
                                .unwrap_or(Value::Null);
                            render_field_row(ui, field, state, &default, th);

                            if field.key == TEMPLATE_FIELD {
                                ui.horizontal(|ui| {
                                    if ui.button("用示例数据测试").clicked() {
                                        let template = settings
                                            .fields
                                            .get(TEMPLATE_FIELD)
                                            .and_then(|s| s.value.as_str())
                                            .unwrap_or_default()
                                            .to_string();
                                        match client.generate_file_name(&template) {
                                            Ok(check) => {
                                                settings.template_check = Some(check);
                                                settings.template_check_error = None;
                                            }
                                            Err(e) => {
                                                settings.template_check = None;
                                                settings.template_check_error = Some(e);
                                            }
                                        }
                                    }
                                    if let Some(check) = &settings.template_check {
                                        if check.ok {
                                            ui.colored_label(th.ok, format!("→ {}", check.relative));
                                        } else {
                                            ui.colored_label(th.bad, format!("模板有问题：{} → {}", check.message, check.relative));
                                        }
                                    }
                                    if let Some(e) = &settings.template_check_error {
                                        ui.colored_label(th.bad, format!("测试失败：{e}"));
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(
                                        "可用变量：roomId、shortId、name、uid、title、areaParent、areaChild、partIndex、qn、now；\
                                         过滤器有 unescape、format_date、time_zone、format_qn 等，写法同 Fluid 模板。",
                                    )
                                    .small()
                                    .color(th.muted),
                                );
                            }
                        }
                    });
            }

            ui.add_space(6.0);
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("保存录制设置").clicked() {
                    save = true;
                }
                if ui.button("全部使用默认").clicked() {
                    for state in settings.fields.values_mut() {
                        state.enabled = false;
                    }
                    save = true;
                }
                if ui.button("重新读取").clicked() {
                    settings.loaded = false;
                    settings.error = None;
                    settings.note = None;
                }
                if let Some(note) = &settings.note {
                    ui.label(egui::RichText::new(note).color(th.muted));
                }
            });
            ui.label(
                egui::RichText::new("勾选框 = 覆盖默认值；不勾选就跟随「全部使用默认」里的核心默认值。")
                    .small()
                    .color(th.muted),
            );
        }

        if save {
            self.save_recording_settings();
        }
    }

    /// 单房间设置弹窗
    fn render_room_dialog(&mut self, ctx: &egui::Context) {
        let th = self.th.clone();
        let mut open = true;
        let mut cancel = false;
        let mut save = false;
        let mut reload = false;

        if let Some(dialog) = self.room_dialog.as_mut() {
            egui::Window::new(format!("房间设置 · {}", dialog.name))
                .open(&mut open)
                .resizable(true)
                .default_size(egui::vec2(660.0, 560.0))
                .show(ctx, |ui| {
                    if let Some(err) = &dialog.error {
                        ui.colored_label(th.bad, err);
                        if ui.button("重新读取").clicked() {
                            reload = true;
                        }
                        return;
                    }
                    if !dialog.loaded {
                        ui.label("正在读取房间设置…");
                        return;
                    }

                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("房间 {}", dialog.room_id)).small().color(th.muted));
                        ui.separator();
                        ui.checkbox(&mut dialog.auto_record, "开播时自动录制");
                    });
                    ui.label(
                        egui::RichText::new("勾选的项覆盖全局设置；不勾选就跟随全局（右边灰字是当前全局值）。")
                            .small()
                            .color(th.muted),
                    );
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .max_height(400.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for group in ["录制", "弹幕"] {
                                egui::CollapsingHeader::new(group)
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        for field in config::room_fields().filter(|f| f.group == group) {
                                            let Some(state) = dialog.fields.get_mut(field.key) else { continue };
                                            let default = dialog
                                                .defaults
                                                .get(field.key)
                                                .cloned()
                                                .unwrap_or(Value::Null);
                                            render_field_row(ui, field, state, &default, &th);
                                        }
                                    });
                            }
                        });

                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("保存").clicked() {
                            save = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                        if ui.button("全部跟随全局").clicked() {
                            for state in dialog.fields.values_mut() {
                                state.enabled = false;
                            }
                            save = true;
                        }
                        if let Some(note) = &dialog.note {
                            ui.label(egui::RichText::new(note).color(th.muted));
                        }
                    });
                });
        }

        if save {
            self.save_room_settings();
        }
        if reload {
            self.load_room_settings();
        }
        if cancel {
            open = false;
        }
        if !open {
            self.room_dialog = None;
        }
    }

    fn render_confirm_dialogs(&mut self, ctx: &egui::Context) {
        if let Some((key, name)) = self.pending_delete.clone() {
            let mut open = true;
            let mut cancel = false;
            let mut confirm = false;
            egui::Window::new("删除房间")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label(format!("确定从列表删除 {name} 吗？"));
                    ui.label(
                        egui::RichText::new("只删除房间条目，已经录好的文件不会被删。")
                            .small()
                            .color(self.th.muted),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(egui::RichText::new("删除").color(self.th.bad)).clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.act(&key, "delete");
                self.pending_delete = None;
            } else if !open {
                self.pending_delete = None;
            }
        }

        if self.confirm_auto_off {
            let mut open = true;
            let mut cancel = false;
            let mut confirm = false;
            egui::Window::new("关闭自动录制")
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    ui.label("把所有房间的「开播自动录制」关掉？之后开播不会自动开始录制。");
                    ui.horizontal(|ui| {
                        if ui.button("全部关闭").clicked() {
                            confirm = true;
                        }
                        if ui.button("取消").clicked() {
                            cancel = true;
                        }
                    });
                });
            if cancel {
                open = false;
            }
            if confirm {
                self.batch("auto_off");
                self.confirm_auto_off = false;
            } else if !open {
                self.confirm_auto_off = false;
            }
        }
    }

    fn level_color(&self, level: &str) -> egui::Color32 {
        let l = level.to_ascii_lowercase();
        if l.starts_with("err") || l.contains("fatal") {
            self.th.bad
        } else if l.starts_with("warn") || l.starts_with("wrn") {
            self.th.warn
        } else {
            self.th.muted
        }
    }

    fn render_logs(&mut self, ctx: &egui::Context) {
        let mut open = self.show_logs;
        let th = self.th.clone();
        let level_filter = self.log_level.clone();

        egui::Window::new("日志")
            .open(&mut open)
            .resizable(true)
            .default_size(egui::vec2(880.0, 480.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("刷新").clicked() {
                        if let Ok(logs) = self.client.fetch_logs() {
                            self.logs = logs;
                        }
                    }
                    egui::ComboBox::from_id_salt("log_level")
                        .selected_text(match self.log_level.as_str() {
                            "Error" => "仅错误",
                            "Warning" => "仅警告",
                            "Information" => "仅信息",
                            _ => "全部级别",
                        })
                        .width(96.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.log_level, String::new(), "全部级别");
                            ui.selectable_value(&mut self.log_level, "Information".to_string(), "仅信息");
                            ui.selectable_value(&mut self.log_level, "Warning".to_string(), "仅警告");
                            ui.selectable_value(&mut self.log_level, "Error".to_string(), "仅错误");
                        });

                    let matches = |log: &&api::LogEntry| {
                        level_filter.is_empty() || log.level.eq_ignore_ascii_case(&level_filter)
                    };
                    if ui.button("复制当前列表").clicked() {
                        let mut text = String::new();
                        for log in self.logs.iter().rev().filter(matches) {
                            text.push_str(&format!("{} [{}] {}\n", log.timestamp, log.level, log.message));
                        }
                        ui.ctx().copy_text(text);
                        self.status = "已复制日志".into();
                    }
                    let count = self.logs.iter().filter(matches).count();
                    ui.label(egui::RichText::new(format!("共 {count} 条")).small().color(th.muted));
                });
                ui.separator();

                egui::ScrollArea::both().stick_to_bottom(true).show(ui, |ui| {
                    egui::Grid::new("log_grid")
                        .num_columns(4)
                        .striped(true)
                        .spacing(egui::vec2(12.0, 2.0))
                        .show(ui, |ui| {
                            ui.label(egui::RichText::new("时间").strong().small());
                            ui.label(egui::RichText::new("级别").strong().small());
                            ui.label(egui::RichText::new("房间").strong().small());
                            ui.label(egui::RichText::new("内容").strong().small());
                            ui.end_row();

                            for log in self.logs.iter().rev().take(300) {
                                if !level_filter.is_empty() && !log.level.eq_ignore_ascii_case(&level_filter) {
                                    continue;
                                }
                                ui.label(egui::RichText::new(short_time(&log.timestamp)).small().color(th.muted));
                                ui.label(egui::RichText::new(&log.level).small().color(self.level_color(&log.level)));
                                ui.label(
                                    egui::RichText::new(
                                        log.room_id.map(|r| r.to_string()).unwrap_or_default(),
                                    )
                                    .small()
                                    .color(th.muted),
                                );
                                ui.label(egui::RichText::new(&log.message).small())
                                    .on_hover_text(&log.message);
                                ui.end_row();
                            }
                        });
                });
            });
        self.show_logs = open;
    }
}

const TEMPLATE_FIELD: &str = "optionalFileNameRecordTemplate";

/// 未覆盖默认值时，展示核心当前的默认值
fn field_preview(kind: Kind, value: &Value) -> String {
    match kind {
        Kind::Bool => config::bool_text(value).to_string(),
        Kind::UInt { unit, .. } => format!("{}{}", value.as_u64().unwrap_or(0), unit),
        Kind::Enum(_) => config::enum_text(kind, value),
        Kind::Text | Kind::Multiline => {
            let text = value.as_str().unwrap_or_default();
            if text.is_empty() {
                "（空）".to_string()
            } else {
                let first = text.lines().next().unwrap_or_default();
                let mut s: String = first.chars().take(48).collect();
                if first.chars().count() > 48 {
                    s.push('…');
                }
                s
            }
        }
    }
}

fn render_editor(ui: &mut egui::Ui, field: &config::Field, state: &mut FieldState) {
    match field.kind {
        Kind::Bool => {
            let mut value = state.value.as_bool().unwrap_or(false);
            if ui.checkbox(&mut value, "开启").changed() {
                state.value = json!(value);
            }
        }
        Kind::UInt { min, max, step, unit } => {
            let mut value = state.value.as_u64().unwrap_or(min as u64) as u32;
            if ui
                .add(
                    egui::DragValue::new(&mut value)
                        .range(min..=max)
                        .speed(step.max(1) as f64)
                        .suffix(unit),
                )
                .changed()
            {
                state.value = json!(value);
            }
        }
        Kind::Text => {
            let mut text = state.value.as_str().unwrap_or_default().to_string();
            if ui
                .add(
                    egui::TextEdit::singleline(&mut text)
                        .desired_width(300.0)
                        .hint_text("留空使用默认"),
                )
                .changed()
            {
                state.value = json!(text);
            }
        }
        Kind::Multiline => {
            // 多行输入在下面单独占一行
        }
        Kind::Enum(options) => {
            let current = state.value.as_i64().unwrap_or(0);
            let label = options
                .iter()
                .find(|(_, v)| *v == current)
                .map(|(l, _)| *l)
                .unwrap_or("—");
            egui::ComboBox::from_id_salt(field.key)
                .selected_text(label)
                .width(190.0)
                .show_ui(ui, |ui| {
                    for (text, value) in options {
                        if ui.selectable_label(current == *value, *text).clicked() {
                            state.value = json!(value);
                        }
                    }
                });
        }
    }
}

fn render_field_row(
    ui: &mut egui::Ui,
    field: &config::Field,
    state: &mut FieldState,
    default: &Value,
    th: &Theme,
) {
    ui.horizontal(|ui| {
        let check = ui.checkbox(&mut state.enabled, "");
        check.on_hover_text("勾选后覆盖核心默认值");
        let label = egui::Label::new(egui::RichText::new(field.label)).truncate();
        let response = ui.add_sized([170.0, 18.0], label);
        if !field.hint.is_empty() {
            response.on_hover_text(field.hint);
        }
        if state.enabled {
            render_editor(ui, field, state);
        } else {
            ui.label(egui::RichText::new(field_preview(field.kind, default)).color(th.muted));
        }
    });

    if state.enabled && matches!(field.kind, Kind::Multiline) {
        let mut text = state.value.as_str().unwrap_or_default().to_string();
        let response = ui.add(
            egui::TextEdit::multiline(&mut text)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .hint_text("留空使用默认"),
        );
        if response.changed() {
            state.value = json!(text);
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.save_settings();
    }
}

fn port_of(url: &str) -> Option<u16> {
    url.rsplit(':').next()?.trim_end_matches('/').parse::<u16>().ok()
}

/// 把主题套到 egui 全局样式上
fn apply_style(ctx: &egui::Context, th: &Theme) {
    let mut style = (*ctx.style()).clone();
    let v = &mut style.visuals;
    v.dark_mode = th.dark;
    v.panel_fill = th.bg;
    v.window_fill = th.card;
    v.extreme_bg_color = th.input;
    v.faint_bg_color = th.card;
    v.override_text_color = Some(th.text);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(0.5, th.line);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, th.text);
    v.widgets.inactive.bg_fill = th.card;
    v.widgets.inactive.weak_bg_fill = th.card;
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, th.line);
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, th.text);
    v.widgets.hovered.bg_fill = th.hover;
    v.widgets.hovered.weak_bg_fill = th.hover;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(0.5, if th.dark {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 60)
    } else {
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 50)
    });
    // strong()/weak() 文本不走 override_text_color，分别取 active/inactive 的字色
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, th.text);
    v.widgets.active.bg_fill = th.hover;
    v.widgets.active.weak_bg_fill = th.hover;
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, th.text);
    v.selection.bg_fill = th.area;
    v.selection.stroke = egui::Stroke::new(1.0, th.up);
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 4.0);
    ctx.set_style(style);
}

/// 安装中文字体：优先用程序目录 `fonts/` 里自带的字体，其次系统字体。
/// 不硬编码用户名，换机器、换安装位置都能找到字体。
fn install_chinese_font(ctx: &egui::Context) {
    let exe_dir = std::env::current_exe().ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let mut candidates: Vec<PathBuf> = Vec::new();

    // 1) 随包分发的字体：fonts/ 下的 ttf/ttc/otf，按文件名排序保证结果稳定
    if let Ok(entries) = std::fs::read_dir(exe_dir.join("fonts")) {
        let mut bundled: Vec<PathBuf> = entries.flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_font_file(p))
            .collect();
        bundled.sort();
        candidates.extend(bundled);
    }

    // 2) Windows 自带字体（同时覆盖简体和繁体）
    let fonts_dir = std::env::var("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    for name in ["msyh.ttc", "msyhbd.ttc", "msyhl.ttc", "simhei.ttf", "deng.ttf", "simsun.ttc"] {
        candidates.push(fonts_dir.join(name));
    }

    // 3) 用户自己装的字体目录（MiSans 等）
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = Path::new(&local).join("Microsoft").join("Windows").join("Fonts");
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut user: Vec<PathBuf> = entries.flatten()
                .map(|e| e.path())
                .filter(|p| is_font_file(p))
                .collect();
            user.sort();
            candidates.extend(user);
        }
    }

    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "chinese".to_owned(),
                egui::FontData::from_owned(bytes).into(),
            );
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "chinese".to_owned());
            fonts.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "chinese".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
}

fn is_font_file(p: &Path) -> bool {
    p.extension()
        .map(|e| {
            let e = e.to_string_lossy().to_ascii_lowercase();
            e == "ttf" || e == "ttc" || e == "otf"
        })
        .unwrap_or(false)
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("RS录播姬");
        println!("  --minimized       启动后最小化到任务栏（录制核心照常在后台运行）");
        println!("  --dump-settings   读取当前核心的录制设置并回写一遍（排错用，不开窗口）");
        println!("  --dump-room <号>  读取/回写某个房间的设置（排错用）");
        println!("  --api <地址>      配合 --dump-settings 指定核心地址");
        println!("环境变量：BLR_CLI_PATH 指定录制核心 CLI 的路径（默认在程序同目录的 cli 文件夹里找）");
        return Ok(());
    }

    // 排错用：不开界面，验证「读设置 -> 打包 -> 回写」这条链路
    if args.iter().any(|a| a == "--dump-settings") {
        let mut cfg = App::load_settings();
        if let Some(i) = args.iter().position(|a| a == "--api") {
            if let Some(url) = args.get(i + 1) {
                cfg.base_url = url.clone();
            }
        }
        let user = if cfg.username.is_empty() { None } else { Some(cfg.username.clone()) };
        let pass = if cfg.password.is_empty() { None } else { Some(cfg.password.clone()) };
        let client = ApiClient::new(cfg.base_url.clone(), user, pass);
        let global = match client.get_global_config() {
            Ok(v) => v,
            Err(e) => {
                eprintln!("读取 {} 的设置失败：{e}", cfg.base_url);
                std::process::exit(1);
            }
        };
        let defaults = client.get_default_config().unwrap_or(Value::Null);
        let mut items = Vec::new();
        for field in config::FIELDS {
            let (enabled, value) = config::read_field(&global, field);
            let default = config::read_default(&defaults, field);
            let shown = if enabled && !value.is_null() { value } else { default.clone() };
            println!(
                "{}\t覆盖={}\t值={}\t默认={}",
                field.key, enabled, shown, default
            );
            items.push((field.key.to_string(), enabled, shown));
        }
        let patch = config::build_patch(&items);
        println!("PATCH={patch}");

        let template = items
            .iter()
            .find(|(key, _, _)| key == TEMPLATE_FIELD)
            .map(|(_, _, value)| value.as_str().unwrap_or_default().to_string())
            .unwrap_or_default();
        match client.generate_file_name(&template) {
            Ok(check) => println!("模板测试：ok={} 路径={}", check.ok, check.relative),
            Err(e) => println!("模板测试失败：{e}"),
        }

        match client.set_global_config(&patch) {
            Ok(_) => println!("回写成功"),
            Err(e) => println!("回写失败：{e}"),
        }
        return Ok(());
    }

    // 排错用：验证单个房间设置的「读 -> 打包 -> 回写」
    if let Some(i) = args.iter().position(|a| a == "--dump-room") {
        let Some(room_id) = args.get(i + 1).and_then(|s| s.parse::<i64>().ok()) else {
            eprintln!("用法：--dump-room <房间号> [--api <地址>]");
            std::process::exit(2);
        };
        let mut cfg = App::load_settings();
        if let Some(j) = args.iter().position(|a| a == "--api") {
            if let Some(url) = args.get(j + 1) {
                cfg.base_url = url.clone();
            }
        }
        let user = if cfg.username.is_empty() { None } else { Some(cfg.username.clone()) };
        let pass = if cfg.password.is_empty() { None } else { Some(cfg.password.clone()) };
        let client = ApiClient::new(cfg.base_url.clone(), user, pass);
        let room_cfg = match client.get_room_config(room_id) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("读取房间 {room_id} 的设置失败：{e}");
                std::process::exit(1);
            }
        };
        let global = client.get_global_config().unwrap_or(Value::Null);
        let defaults = client.get_default_config().unwrap_or(Value::Null);
        let mut items = Vec::new();
        for field in config::room_fields() {
            let (enabled, value) = config::read_field(&room_cfg, field);
            let inherited = config::effective_global(&global, &defaults, field);
            let shown = if enabled && !value.is_null() { value } else { inherited.clone() };
            println!("{}\t覆盖={}\t值={}\t全局={}", field.key, enabled, shown, inherited);
            items.push((field.key.to_string(), enabled, shown));
        }
        let mut body = config::build_patch(&items);
        if let Value::Object(map) = &mut body {
            map.insert(
                "autoRecord".to_string(),
                Value::Bool(room_cfg.get("autoRecord").and_then(Value::as_bool).unwrap_or(true)),
            );
        }
        println!("PATCH={body}");
        match client.set_room_config(room_id, &body) {
            Ok(_) => println!("回写成功"),
            Err(e) => println!("回写失败：{e}"),
        }
        return Ok(());
    }

    // 排错用：不开界面，走一遍「添加房间」的请求
    if let Some(i) = args.iter().position(|a| a == "--add-room") {
        let Some(room_id) = args.get(i + 1).and_then(|s| s.parse::<i64>().ok()) else {
            eprintln!("用法：--add-room <房间号> [--api <地址>]");
            std::process::exit(2);
        };
        let mut cfg = App::load_settings();
        if let Some(j) = args.iter().position(|a| a == "--api") {
            if let Some(url) = args.get(j + 1) {
                cfg.base_url = url.clone();
            }
        }
        let client = ApiClient::new(cfg.base_url.clone(), None, None);
        match client.add_room(room_id, true) {
            Ok(()) => println!("添加成功：{room_id}"),
            Err(e) => println!("添加失败：{e}"),
        }
        return Ok(());
    }

    let minimized = args.iter().any(|a| a == "--minimized");
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1100.0, 720.0])
        .with_title("RS录播姬");
    let options = eframe::NativeOptions {
        viewport,
        // 关窗后正常返回，让 App 的 Drop 收尾能跑到
        run_and_return: true,
        ..Default::default()
    };
    eframe::run_native(
        "RS录播姬",
        options,
        Box::new(|cc| {
            install_chinese_font(&cc.egui_ctx);
            let mut app = App::new();
            apply_style(&cc.egui_ctx, &app.th);
            if minimized {
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            Ok(Box::new(app))
        }),
    )
}


#[cfg(test)]
mod tests {
    use super::App;

    #[test]
    fn parse_room_input_variants() {
        assert_eq!(App::parse_room_input("12345").unwrap(), 12345);
        assert_eq!(App::parse_room_input(" https://live.bilibili.com/6789?x=1 ").unwrap(), 6789);
        assert_eq!(App::parse_room_input("https://live.bilibili.com/blanc/123").unwrap(), 123);
        assert_eq!(App::parse_room_input("https://live.bilibili.com/h5/456").unwrap(), 456);
        assert_eq!(App::parse_room_input("https://live.bilibili.com/1?room_id=999").unwrap(), 1);
        assert!(App::parse_room_input("").is_err());
        assert!(App::parse_room_input("abc").is_err());
        assert!(App::parse_room_input("https://space.bilibili.com/123").is_err());
        assert!(App::parse_room_input("0").is_err());
    }

    #[test]
    fn theme_mode_is_respected() {
        // 手动选过深色/浅色后，不再由系统主题决定
        assert!(super::theme_dark_for("dark"));
        assert!(!super::theme_dark_for("light"));
        assert_eq!(super::next_theme_mode(true), "light");
        assert_eq!(super::next_theme_mode(false), "dark");
        // 只有 system 才走每 5 秒检查系统主题的分支，手动选定后必须完全停掉
        assert!(super::follows_system("system"));
        assert!(super::follows_system(""));
        assert!(!super::follows_system("light"));
        assert!(!super::follows_system("dark"));
        // 设置文件里字段名是 camelCase，旧文件缺这个键时要能落到 system
        let cfg: super::Config = serde_json::from_str(r#"{"baseUrl":"http://localhost:2356"}"#).unwrap();
        assert_eq!(cfg.theme_mode, "system");
        let json = serde_json::to_string(&cfg).unwrap();
        assert!(json.contains("\"themeMode\":\"system\""));
    }
}
