#![cfg_attr(not(test), windows_subsystem = "windows")]
#![allow(non_snake_case)]
use std::{
    cell::Cell,
    collections::BTreeMap,
    fs,
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::null,
};
type H = isize;
type Groups = BTreeMap<u32, Vec<(u32, String, String)>>;
#[cfg(test)]
fn read(path: &Path) -> Result<Groups, String> {
    let b = fs::read(path).map_err(|_| "无法读取配置，请检查文件权限。")?;
    parse(&decode(&b)?)
}
fn decode(b: &[u8]) -> Result<String, String> {
    let s = if b.starts_with(&[255, 254]) {
        if b.len() % 2 != 0 {
            return Err("UTF-16 文件不完整".into());
        }
        String::from_utf16(
            &b[2..]
                .chunks_exact(2)
                .map(|x| u16::from_le_bytes([x[0], x[1]]))
                .collect::<Vec<_>>(),
        )
        .map_err(|_| "UTF-16 编码错误")?
    } else {
        String::from_utf8(b.to_vec()).map_err(|_| "仅支持 UTF-16LE 带 BOM 或 UTF-8")?
    };
    Ok(s.trim_start_matches('\u{feff}').to_owned())
}
fn parse(s: &str) -> Result<Groups, String> {
    let mut fields = BTreeMap::new();
    let mut section = "";
    for line in s.lines() {
        if line.starts_with('[') {
            section = line.trim();
            continue;
        }
        if let Some((key, val)) = line.split_once('=') {
            if let Some(i) = key
                .strip_prefix("text_")
                .and_then(|x| x.parse::<usize>().ok())
            {
                if fields.insert((section, i), val).is_some() {
                    return Err(format!("重复记录 {i}"));
                }
            }
        }
    }
    let mut groups = Groups::new();
    for (&(section, i), &row) in &fields {
        if section != "[list_text]" {
            continue;
        }
        let err = || format!("第 {i} 号记录格式或快捷键不支持。");
        let (key, val) = row.split_once('=').ok_or_else(err)?;
        let body = val.strip_suffix("<E<N<D|").ok_or_else(err)?;
        if body.is_empty() {
            continue;
        }
        let k = key.strip_prefix("L-Win+").ok_or_else(err)?;
        if k.len() != 1 || !k.as_bytes()[0].is_ascii_alphanumeric() {
            return Err(err());
        }
        let label = fields.get(&("[list_label]", i)).copied().unwrap_or("");
        let name = if label.trim().is_empty() {
            format!("条目 {i:03}")
        } else {
            label.replace('&', "&&").replace(['\t', '\0'], " ")
        };
        let order = fields
            .get(&("[list_order]", i))
            .unwrap_or(&"0")
            .parse()
            .map_err(|_| err())?;
        groups
            .entry(k.as_bytes()[0].to_ascii_uppercase() as u32)
            .or_default()
            .push((order, name, body.into()));
    }
    if groups.is_empty() && !s.lines().any(|x| x.trim() == "[list_text]") {
        return Err("缺少 list_text 配置段。".into());
    }
    for group in groups.values_mut() {
        group.sort_by_key(|x| x.0)
    }
    Ok(groups)
}
fn expand(s: &str, d: [u16; 8]) -> String {
    s.replace("%YYYY%", &format!("{:04}", d[0]))
        .replace("%MM%", &format!("{:02}", d[1]))
        .replace("%DD%", &format!("{:02}", d[3]))
}
fn locate() -> Result<PathBuf, String> {
    if let Some(p) = std::env::args_os().nth(1) {
        return Ok(p.into());
    }
    let mut dir = std::env::current_exe().map_err(|_| "无法定位程序")?;
    dir.pop();
    let own = dir.join("RustPaste.ini");
    if own.exists() {
        return Ok(own);
    }
    let normal = dir.join("QuickTextPaste.ini");
    if normal.is_file() {
        return Ok(normal);
    }
    let files: Vec<_> = fs::read_dir(dir)
        .map_err(|_| "无法读取目录")?
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .to_lowercase()
                .ends_with("_quicktextpaste.ini")
        })
        .collect();
    if files.len() == 1 {
        return Ok(files[0].path());
    }
    if files.is_empty() {
        return Ok(own);
    }
    Err("存在多份配置，请把需要导入的 INI 拖到程序图标上。".into())
}
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
struct Msg {
    hwnd: H,
    msg: u32,
    w: usize,
    l: H,
    time: u32,
    pt: Point,
    private: u32,
}
#[repr(C)]
struct Tray {
    size: u32,
    hwnd: H,
    id: u32,
    flags: u32,
    msg: u32,
    icon: H,
    tip: [u16; 128],
    rest: [u8; 680],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Input {
    kind: u32,
    pad: u32,
    key: u16,
    scan: u16,
    flags: u32,
    time: u32,
    padding: u32,
    extra: usize,
    tail: u64,
}
#[repr(C)]
struct Gui {
    size: u32,
    flags: u32,
    active: H,
    focus: H,
    capture: H,
    menu: H,
    moving: H,
    caret: H,
    rect: [i32; 4],
}
#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(t: *mut [u16; 8]);
    fn GetModuleHandleW(n: *const u16) -> H;
    fn CreateMutexW(a: H, b: i32, n: *const u16) -> H;
    fn GetLastError() -> u32;
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(op: u32, t: *mut Tray) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex: u32,
        c: *const u16,
        t: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        p: H,
        m: H,
        i: H,
        a: H,
    ) -> H;
    fn SetWindowLongPtrW(h: H, i: i32, v: H) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: H) -> H;
    fn GetMessageW(m: *mut Msg, h: H, a: u32, b: u32) -> i32;
    fn DispatchMessageW(m: *const Msg) -> H;
    fn PeekMessageW(m: *mut Msg, h: H, a: u32, b: u32, remove: u32) -> i32;
    fn PostMessageW(h: H, m: u32, w: usize, l: H) -> i32;
    fn RegisterWindowMessageW(s: *const u16) -> u32;
    fn SetWindowsHookExW(
        t: i32,
        p: unsafe extern "system" fn(i32, usize, H) -> H,
        i: H,
        d: u32,
    ) -> H;
    fn CallNextHookEx(h: H, c: i32, w: usize, l: H) -> H;
    fn UnhookWindowsHookEx(h: H) -> i32;
    fn GetAsyncKeyState(k: i32) -> i16;
    fn GetForegroundWindow() -> H;
    fn SetForegroundWindow(h: H) -> i32;
    fn GetGUIThreadInfo(t: u32, g: *mut Gui) -> i32;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn LoadImageW(i: H, name: usize, kind: u32, w: i32, h: i32, flags: u32) -> H;
    fn GetSystemMetrics(id: i32) -> i32;
    fn DrawIconEx(
        dc: H,
        x: i32,
        y: i32,
        icon: H,
        w: i32,
        h: i32,
        step: u32,
        brush: H,
        flags: u32,
    ) -> i32;
    fn MessageBoxW(h: H, s: *const u16, t: *const u16, f: u32) -> i32;
    fn CreatePopupMenu() -> H;
    fn AppendMenuW(h: H, f: u32, id: usize, s: *const u16) -> i32;
    fn TrackPopupMenu(h: H, f: u32, x: i32, y: i32, r: i32, w: H, p: H) -> i32;
    fn DestroyMenu(h: H) -> i32;
    fn SendInput(n: u32, p: *const Input, size: i32) -> u32;
    fn SetProcessDPIAware() -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn info(s: &str) {
    unsafe {
        MessageBoxW(
            0,
            wide(s).as_ptr(),
            wide("键贴  ·  RustPaste").as_ptr(),
            0x10040,
        );
    }
}
const MENU: u32 = 0x8001;
const OPEN: u32 = 0x8002;
const CONTROL: u32 = 0x8003;
thread_local! {
 static WINDOW:Cell<H>=Cell::new(0);
 static MASK:Cell<u64>=Cell::new(0);
 static HELD:Cell<u64>=Cell::new(0);
 static BUSY:Cell<bool>=Cell::new(false);
}
unsafe extern "system" fn proc(h: H, m: u32, w: usize, l: H) -> H {
    if m == MENU && l == 0x202 {
        PostMessageW(h, ACTION, 100, 0);
        return 0;
    }
    if m == MENU && l == 0x205 {
        PostMessageW(h, CONTROL, 0, 0);
        return 0;
    }
    DefWindowProcW(h, m, w, l)
}
fn bit(k: u32) -> u64 {
    1u64 << (k - 48)
}
unsafe fn down(k: i32) -> bool {
    GetAsyncKeyState(k) < 0
}
unsafe extern "system" fn hook(c: i32, w: usize, l: H) -> H {
    if c == 0 {
        let p = l as *const u32;
        let k = *p;
        if (48..=90).contains(&k) && *p.add(2) & 16 == 0 {
            let b = bit(k);
            if HELD.get() & b != 0 {
                if w & 1 != 0 {
                    HELD.set(HELD.get() & !b)
                }
                return 1;
            }
            if w & 1 == 0
                && MASK.get() & b != 0
                && down(91)
                && ![16, 17, 18, 92].iter().any(|&v| down(v))
            {
                HELD.set(HELD.get() | b);
                if !BUSY.replace(true) {
                    PostMessageW(WINDOW.get(), OPEN, k as usize, GetForegroundWindow());
                }
                return 1;
            }
        }
    }
    CallNextHookEx(0, c, w, l)
}
unsafe fn menu(h: H, names: &[&str]) -> usize {
    let m = CreatePopupMenu();
    let mut pt = Point::default();
    GetCursorPos(&mut pt);
    for (i, name) in names.iter().enumerate() {
        AppendMenuW(
            m,
            if name.is_empty() { 0x800 } else { 0 },
            i + 1,
            wide(name).as_ptr(),
        );
    }
    SetForegroundWindow(h);
    let id = TrackPopupMenu(m, 0x182, pt.x, pt.y, 0, h, 0);
    DestroyMenu(m);
    PostMessageW(h, 0, 0, 0);
    id as usize
}
unsafe fn focus() -> H {
    let mut g: Gui = zeroed();
    g.size = size_of::<Gui>() as u32;
    if GetGUIThreadInfo(0, &mut g) == 0 {
        0
    } else {
        g.focus
    }
}
fn events(s: &str) -> Vec<Input> {
    let mut v = Vec::new();
    for u in s.encode_utf16() {
        for flags in [4, 6] {
            v.push(Input {
                kind: 1,
                pad: 0,
                key: 0,
                scan: u,
                flags,
                time: 0,
                padding: 0,
                extra: 0,
                tail: 0,
            });
        }
    }
    v
}
extern "system" {
    fn GlobalAlloc(flags: u32, size: usize) -> H;
    fn GlobalLock(handle: H) -> *mut u8;
    fn GlobalUnlock(handle: H) -> i32;
    fn GlobalFree(handle: H) -> H;
    fn OpenClipboard(owner: H) -> i32;
    fn EmptyClipboard() -> i32;
    fn CloseClipboard() -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    fn SetClipboardData(format: u32, handle: H) -> H;
}
unsafe fn copy_local(h: H, text: &str) -> bool {
    with_clipboard_buffers(text, |entries| {
        for _ in 0..10 {
            if OpenClipboard(h) != 0 {
                let mut ok = EmptyClipboard() != 0;
                // Publish the privacy flags before the Unicode text.
                for (format, handle) in entries {
                    if !ok || SetClipboardData(*format, *handle) == 0 {
                        ok = false;
                        break;
                    }
                    *handle = 0; // Windows now owns the buffer.
                }
                return CloseClipboard() != 0 && ok;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        false
    })
}
unsafe fn with_clipboard_buffers(
    text: &str,
    send: impl FnOnce(&mut [(u32, H); 3]) -> bool,
) -> bool {
    let cloud = RegisterClipboardFormatW(wide("CanUploadToCloudClipboard").as_ptr());
    let history = RegisterClipboardFormatW(wide("CanIncludeInClipboardHistory").as_ptr());
    if cloud == 0 || history == 0 {
        return false;
    }
    let data = wide(text);
    // Prepare all movable buffers before touching the existing clipboard.
    let mut entries = [(cloud, 0isize), (history, 0), (13, 0)];
    let ok = (|| {
        for (i, (_, handle)) in entries.iter_mut().enumerate() {
            *handle = GlobalAlloc(0x42, if i == 2 { data.len() * 2 } else { 4 });
            if *handle == 0 {
                return false;
            }
            let p = GlobalLock(*handle);
            if p.is_null() {
                return false;
            }
            if i == 2 {
                std::ptr::copy_nonoverlapping(data.as_ptr(), p.cast(), data.len())
            } else {
                p.cast::<u32>().write(i as u32)
            }
            GlobalUnlock(*handle);
        }
        send(&mut entries)
    })();
    for (_, handle) in entries {
        if handle != 0 {
            GlobalFree(handle);
        }
    }
    ok
}
const MODES: [&str; 3] = ["输入并复制", "仅输入", "仅复制"];
unsafe fn choose(h: H, target: H, items: &[(u32, String, String)], mode: usize) {
    if target == 0 || target != GetForegroundWindow() {
        return;
    }
    let old = focus();
    if old == 0 {
        return;
    }
    // Mask the Windows key release so it does not open Start.
    if down(91) {
        let mut mask = events(" ");
        for e in &mut mask {
            e.key = 0xe8;
            e.scan = 0;
            e.flags &= 2;
        }
        SendInput(2, mask.as_ptr(), size_of::<Input>() as i32);
    }
    let i = if items.len() == 1 {
        1
    } else {
        menu(h, &items.iter().map(|x| x.1.as_str()).collect::<Vec<_>>())
    };
    if GetForegroundWindow() == h {
        SetForegroundWindow(target);
    }
    if i == 0 {
        return;
    }
    let mut pending: Msg = zeroed();
    for _ in 0..150 {
        // Allow pending low-level key-up notifications to run on this thread.
        PeekMessageW(&mut pending, 0, 0, 0, 0);
        let current = GetForegroundWindow();
        if current == h || current == 0 || (current == target && focus() == 0) {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        if current != target || focus() != old {
            return;
        }
        if HELD.get() == 0 && ![1, 2, 13, 16, 17, 18, 91, 92].iter().any(|&v| down(v)) {
            let mut d = [0; 8];
            GetLocalTime(&mut d);
            let text = expand(&items[i - 1].2, d);
            let data = events(&text);
            if focus() != old || GetForegroundWindow() != target {
                return;
            }
            if mode != 2
                && SendInput(data.len() as u32, data.as_ptr(), size_of::<Input>() as i32)
                    != data.len() as u32
            {
                info("输入未完成，请检查目标窗口权限。");
                return;
            }
            if mode != 1 && !copy_local(h, &text) {
                info(if mode == 0 {
                    "已输入，但写入剪贴板失败。"
                } else {
                    "写入剪贴板失败，请重试。"
                });
            }
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
fn summary(groups: &Groups) -> String {
    groups
        .iter()
        .map(|(k, v)| format!("左 Win + {}　{} 项", *k as u8 as char, v.len()))
        .collect::<Vec<_>>()
        .join("\n")
}

const ACTION: u32 = 0x8004;
const EMPTY: &str =
    "[Program]\r\nlistcmd_count=0\r\n[list_text]\r\n[list_order]\r\n[list_label]\r\n";
struct Doc {
    path: PathBuf,
    bytes: Option<Vec<u8>>,
    text: String,
    groups: Groups,
    ids: Vec<usize>,
}
impl Doc {
    fn load(path: PathBuf) -> Result<Self, String> {
        let bytes = match fs::read(&path) {
            Ok(b) => Some(b),
            Err(e)
                if e.kind() == std::io::ErrorKind::NotFound
                    && path.file_name().unwrap_or_default() == "RustPaste.ini" =>
            {
                None
            }
            _ => return Err("无法读取配置文件".into()),
        };
        let text = if let Some(b) = &bytes {
            decode(b)?
        } else {
            EMPTY.into()
        };
        Self::from(path, bytes, text)
    }
    fn from(path: PathBuf, bytes: Option<Vec<u8>>, text: String) -> Result<Self, String> {
        let groups = parse(&text)?;
        let mut section = "";
        let mut ids = Vec::new();
        let mut order = BTreeMap::new();
        for l in text.lines() {
            if l.starts_with('[') {
                section = l.trim()
            }
            if section == "[list_order]" {
                if let Some((k, v)) = l.split_once('=') {
                    if let Some(n) = k
                        .strip_prefix("text_")
                        .and_then(|x| x.parse::<usize>().ok())
                    {
                        order.insert(n, v.parse::<u32>().unwrap_or(0));
                    }
                }
            }
            if section == "[list_text]" {
                if let Some((k, v)) = l.split_once('=') {
                    if let Some(n) = k
                        .strip_prefix("text_")
                        .and_then(|x| x.parse::<usize>().ok())
                    {
                        if !v.ends_with("=<E<N<D|") || v.matches('=').count() > 1 {
                            ids.push(n)
                        }
                    }
                }
            }
        }
        ids.sort_by_key(|id| (order.get(id).copied().unwrap_or(0), *id));
        Ok(Self {
            path,
            bytes,
            text,
            groups,
            ids,
        })
    }
    fn field(&self, sec: &str, id: usize) -> &str {
        let mut inside = false;
        for l in self.text.lines() {
            if l.starts_with('[') {
                inside = l.trim() == sec
            }
            if inside {
                if let Some((k, v)) = l.split_once('=') {
                    if k.strip_prefix("text_")
                        .and_then(|x| x.parse::<usize>().ok())
                        == Some(id)
                    {
                        return v;
                    }
                }
            }
        }
        ""
    }
    fn item(&self, id: usize) -> (&str, &str, &str) {
        let (key, v) = self.field("[list_text]", id).split_once('=').unwrap();
        (
            key,
            self.field("[list_label]", id),
            v.strip_suffix("<E<N<D|").unwrap(),
        )
    }
    fn change(
        &mut self,
        selected: Option<usize>,
        key: &str,
        name: &str,
        body: &str,
    ) -> Result<(), String> {
        if body.contains(['\r', '\n', '\0'])
            || body.contains("<E<N<D|")
            || name.contains(['\r', '\n', '\0'])
        {
            return Err("不能包含换行或配置结束标记。".into());
        }
        let mut lines: Vec<String> = self.text.lines().map(String::from).collect();
        let count = lines
            .iter()
            .filter_map(|l| {
                l.strip_prefix("text_")?
                    .split_once('=')?
                    .0
                    .parse::<usize>()
                    .ok()
            })
            .max()
            .map_or(0, |n| n.saturating_add(1));
        let id = selected.unwrap_or(count);
        if id > 99999 {
            return Err("配置序号超出范围".into());
        }
        let prefix = format!("text_{id:03}=");
        for (sec, value) in [
            ("[list_text]", format!("{key}={body}<E<N<D|")),
            ("[list_label]", name.into()),
            ("[list_order]", "0".into()),
        ] {
            let start = match lines.iter().position(|x| x.trim() == sec) {
                Some(p) => p + 1,
                None => {
                    lines.push(sec.into());
                    lines.len()
                }
            };
            let end = lines[start..]
                .iter()
                .position(|x| x.starts_with('['))
                .map_or(lines.len(), |n| n + start);
            let row = format!("{prefix}{value}");
            if let Some(old) = lines[start..end]
                .iter_mut()
                .find(|x| x.starts_with(&prefix))
            {
                if sec != "[list_order]" || body.is_empty() {
                    *old = row
                }
            } else {
                lines.insert(end, row)
            }
        }
        if selected.is_none() {
            let n = format!("listcmd_count={}", count + 1);
            if let Some(old) = lines.iter_mut().find(|x| x.starts_with("listcmd_count=")) {
                *old = n
            } else if let Some(i) = lines.iter().position(|x| x == "[Program]") {
                lines.insert(i + 1, n)
            } else {
                lines.insert(0, n);
                lines.insert(0, "[Program]".into())
            }
        }
        let mut expected = self.ids.clone();
        if body.is_empty() {
            expected.retain(|x| *x != id)
        } else if selected.is_none() {
            expected.push(id)
        }
        self.persist(lines, expected)
    }
    fn reorder(&mut self, index: usize, target: usize) -> Result<(), String> {
        let mut ids = self.ids.clone();
        let id = ids.remove(index);
        ids.insert(target, id);
        self.persist(self.text.lines().map(String::from).collect(), ids)
    }
    fn persist(&mut self, mut lines: Vec<String>, expected: Vec<usize>) -> Result<(), String> {
        use std::io::Write;
        let dest = self.path.with_file_name("RustPaste.ini");
        let creating = self.bytes.is_none() || dest != self.path;
        if creating && dest.exists() {
            return Err("已有 RustPaste.ini。请直接启动程序编辑该文件，避免覆盖。".into());
        }
        let start = match lines.iter().position(|x| x.trim() == "[list_order]") {
            Some(i) => i + 1,
            None => {
                lines.push("[list_order]".into());
                lines.len()
            }
        };
        let end = lines[start..]
            .iter()
            .position(|x| x.starts_with('['))
            .map_or(lines.len(), |n| n + start);
        let mut ranks: BTreeMap<usize, usize> = expected
            .iter()
            .enumerate()
            .map(|(n, id)| (*id, n + 1))
            .collect();
        for line in &mut lines[start..end] {
            if let Some(id) = line
                .strip_prefix("text_")
                .and_then(|s| s.split_once('='))
                .and_then(|(k, _)| k.parse::<usize>().ok())
            {
                if let Some(n) = ranks.remove(&id) {
                    *line = format!("text_{id:03}={n}")
                }
            }
        }
        lines.splice(
            end..end,
            ranks.into_iter().map(|(id, n)| format!("text_{id:03}={n}")),
        );
        let nl = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let text = lines.join(nl) + nl;
        let bytes = if self
            .bytes
            .as_ref()
            .map_or(true, |b| b.starts_with(&[255, 254]))
        {
            std::iter::once(0xfeffu16)
                .chain(text.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect()
        } else {
            let mut b = Vec::new();
            if self.bytes.as_ref().unwrap().starts_with(&[239, 187, 191]) {
                b.extend([239, 187, 191]);
            }
            b.extend(text.as_bytes());
            b
        };
        let next = Self::from(dest.clone(), Some(bytes), text)?;
        if next.ids != expected {
            return Err("条目校验失败，未保存。".into());
        }
        if self.bytes.is_some() && fs::read(&self.path).ok() != self.bytes {
            return Err("配置已被其他程序修改，请重新加载后再编辑。".into());
        }
        let tmp = dest.with_extension(format!("{}.tmp", std::process::id()));
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|_| "无法创建临时文件，请检查目录写权限。")?;
        let written = f
            .write_all(next.bytes.as_ref().unwrap())
            .and_then(|_| f.sync_all());
        drop(f);
        use std::os::windows::ffi::OsStrExt;
        let w = |p: &Path| {
            p.as_os_str()
                .encode_wide()
                .chain(Some(0))
                .collect::<Vec<_>>()
        };
        if written.is_err()
            || unsafe {
                MoveFileExW(
                    w(&tmp).as_ptr(),
                    w(&dest).as_ptr(),
                    if creating { 8 } else { 9 },
                )
            } == 0
        {
            let _ = fs::remove_file(tmp);
            return Err("保存失败，请检查文件占用或写权限。".into());
        }
        *self = next;
        Ok(())
    }
}
extern "system" {
    fn MoveFileExW(a: *const u16, b: *const u16, flags: u32) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> H;
    fn CreateDialogIndirectParamW(
        i: H,
        t: *const u32,
        h: H,
        p: unsafe extern "system" fn(H, u32, usize, H) -> H,
        l: H,
    ) -> H;
    fn SendMessageW(h: H, m: u32, w: usize, l: H) -> H;
    fn ShowWindow(h: H, n: i32) -> i32;
    fn GetDlgItem(h: H, id: i32) -> H;
    fn SetWindowTextW(h: H, s: *const u16) -> i32;
    fn GetWindowTextLengthW(h: H) -> i32;
    fn GetWindowTextW(h: H, b: *mut u16, n: i32) -> i32;
    fn EnableWindow(h: H, b: i32) -> i32;
    fn SetFocus(h: H) -> H;
    fn IsDialogMessageW(h: H, msg: *mut Msg) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn InvalidateRect(h: H, r: H, erase: i32) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct R(i32, i32, i32, i32);
#[repr(C)]
struct Draw {
    kind: u32,
    id: u32,
    index: u32,
    action: u32,
    state: u32,
    win: H,
    dc: H,
    r: R,
    data: usize,
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateFontW(
        height: i32,
        w: i32,
        e: i32,
        o: i32,
        weight: i32,
        it: u32,
        un: u32,
        st: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        name: *const u16,
    ) -> H;
    fn GetStockObject(i: i32) -> H;
    fn SetDCBrushColor(dc: H, c: u32) -> u32;
    fn SetDCPenColor(dc: H, c: u32) -> u32;
    fn SetTextColor(dc: H, c: u32) -> u32;
    fn SetBkColor(dc: H, c: u32) -> u32;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn RoundRect(dc: H, a: i32, b: i32, c: i32, d: i32, x: i32, y: i32) -> i32;
    fn SelectObject(dc: H, obj: H) -> H;
    fn DeleteObject(obj: H) -> i32;
    fn SaveDC(dc: H) -> i32;
    fn RestoreDC(dc: H, n: i32) -> i32;
}
extern "system" {
    fn MapDialogRect(h: H, r: *mut R) -> i32;
    fn DrawTextW(dc: H, text: *const u16, len: i32, r: *mut R, flags: u32) -> i32;
    fn GetWindowRect(h: H, r: *mut R) -> i32;
    fn BeginPaint(h: H, ps: *mut [u64; 12]) -> H;
    fn EndPaint(h: H, ps: *mut [u64; 12]) -> i32;
    fn GetFocus() -> H;
    fn GetParent(h: H) -> H;
    fn SetCursor(c: H) -> H;
    fn LoadCursorW(i: H, n: usize) -> H;
    fn GetDlgCtrlID(h: H) -> i32;
}
const INK: u32 = 0x18243a;
const SOFT: u32 = 0x62718a;
const BLUE: u32 = 0x315ee8;
const EDGE: u32 = 0xd9e1ee;
const BG: u32 = 0xf5f7fc;
const WHITE: u32 = 0xffffff;
fn rgb(c: u32) -> u32 {
    c.swap_bytes() >> 8
}
struct Canvas(H, H);
impl Canvas {
    unsafe fn r(&self, x: i32, y: i32, w: i32, h: i32) -> R {
        let mut r = R(x, y, x + w, y + h);
        MapDialogRect(self.0, &mut r);
        r
    }
    unsafe fn box_(&self, r: R, c: u32, edge: u32, rad: i32) {
        let d = self.1;
        SelectObject(d, GetStockObject(18));
        SelectObject(d, GetStockObject(19));
        SetDCBrushColor(d, rgb(c));
        SetDCPenColor(d, rgb(edge));
        let k = self.r(0, 0, rad, 0).2;
        RoundRect(d, r.0, r.1, r.2, r.3, k, k);
    }
    unsafe fn text(&self, mut r: R, s: &str, size: i32, bold: bool, c: u32, center: bool) {
        let d = self.1;
        let icon = s.starts_with('\u{e000}');
        let font = CreateFontW(
            -self.r(0, 0, 0, size).3,
            0,
            0,
            0,
            if bold { 650 } else { 400 },
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide(if icon {
                "Segoe MDL2 Assets"
            } else if s.is_ascii() {
                "Segoe UI"
            } else {
                "Microsoft YaHei UI"
            })
            .as_ptr(),
        );
        let old = SelectObject(d, font);
        SetBkMode(d, 1);
        SetTextColor(d, rgb(c));
        DrawTextW(
            d,
            wide(s.trim_start_matches('\u{e000}')).as_ptr(),
            -1,
            &mut r,
            0x8824 | center as u32,
        );
        SelectObject(d, old);
        DeleteObject(font);
    }
    unsafe fn paint(&self) {
        let h = self.0;
        let b = |x, y, w, t, c, e, r| self.box_(self.r(x, y, w, t), c, e, r);
        let txt = |x, y, w, t, s: &str, size, bold, c| {
            self.text(self.r(x, y, w, t), s, size, bold, c, false)
        };
        b(0, 0, 438, 272, BG, BG, 0);
        let logo = self.r(16, 12, 20, 18);
        let size = (logo.2 - logo.0).min(logo.3 - logo.1);
        DrawIconEx(
            self.1,
            logo.0,
            logo.1,
            SendMessageW(h, 0x7f, 1, 0),
            size,
            size,
            0,
            0,
            3,
        );
        txt(42, 10, 69, 20, "RustPaste", 11, true, INK);
        txt(109, 12, 120, 18, "密码与快捷键", 7, false, SOFT);
        b(14, 40, 174, 207, WHITE, 0xe5eaf3, 14);
        b(198, 40, 224, 207, WHITE, 0xe5eaf3, 14);
        txt(25, 48, 55, 16, "密码列表", 8, true, INK);
        let count = SendMessageW(GetDlgItem(h, 10), 0x18b, 0, 0);
        b(67, 50, 18, 12, 0xedf1fb, 0xedf1fb, 10);
        self.text(
            self.r(67, 50, 18, 12),
            &count.max(0).to_string(),
            6,
            true,
            SOFT,
            true,
        );
        b(24, 70, 154, 1, 0xeff2f7, 0xeff2f7, 0);
        if count == 0 {
            self.text(
                self.r(20, 136, 162, 24),
                "点击「新增」添加第一条密码",
                7,
                false,
                SOFT,
                true,
            )
        }
        let existing = SendMessageW(GetDlgItem(h, 10), 0x188, 0, 0) >= 0;
        txt(
            212,
            48,
            122,
            16,
            if existing {
                "编辑密码"
            } else {
                "新增密码"
            },
            9,
            true,
            INK,
        );
        txt(212, 72, 100, 12, "菜单名称", 7, true, INK);
        txt(212, 110, 80, 12, "密码模板", 7, true, INK);
        for (id, y) in [(12, 86), (13, 124)] {
            b(
                212,
                y,
                196,
                20,
                WHITE,
                if GetFocus() == GetDlgItem(h, id) {
                    BLUE
                } else {
                    EDGE
                },
                8,
            );
        }
        txt(212, 148, 44, 15, "插入日期", 6, false, SOFT);
        txt(212, 170, 84, 12, "快捷键", 7, true, INK);
        txt(
            302,
            185,
            107,
            20,
            "同一快捷键可绑定多条密码",
            6,
            false,
            SOFT,
        );
        b(212, 214, 196, 1, 0xeff2f7, 0xeff2f7, 0);
        txt(298, 251, 135, 16, "配置以明文保存在本机", 6, false, SOFT);
    }
    unsafe fn draw(&self, d: &Draw) {
        let id = d.id;
        let r = d.r;
        if id == 10 {
            self.box_(r, WHITE, WHITE, 0);
            if d.index == u32::MAX {
                return;
            }
            let len = SendMessageW(d.win, 0x18a, d.index as usize, 0);
            if len < 0 {
                return;
            }
            let mut data = vec![0u16; len as usize + 1];
            SendMessageW(d.win, 0x189, d.index as usize, data.as_mut_ptr() as H);
            let s = String::from_utf16_lossy(&data[..len as usize]);
            let (key, name) = s.split_once('\t').unwrap_or(("", &s));
            let on = d.state & 1 != 0;
            let k = self.r(0, 0, 1, 1).2;
            if on {
                self.box_(R(r.0, r.1 + 1, r.2, r.3 - 1), 0xeaf0ff, 0xeaf0ff, 9)
            }
            let x = r.2 - 48 * k;
            self.text(
                R(r.0 + 6 * k, r.1, x - 2 * k, r.3),
                name,
                7,
                on,
                if on { BLUE } else { INK },
                false,
            );
            let tag = R(x, r.1 + 4 * k, r.2 - 5 * k, r.3 - 4 * k);
            self.box_(
                tag,
                if on { WHITE } else { BG },
                if on { 0xcddafe } else { 0xe8edf6 },
                6,
            );
            self.text(tag, key, 6, true, if on { BLUE } else { SOFT }, true);
            return;
        }
        let down = d.state & 1 != 0;
        let off = d.state & 4 != 0;
        let base = if id == 101 { BG } else { WHITE };
        self.box_(r, base, base, 0);
        let (label, bg, fg, edge) = match id {
            23 | 24 => (
                value(self.0, id as i32),
                if off { WHITE } else { BG },
                if off { 0xa5b1c4 } else { INK },
                if off { 0xeff2f7 } else { EDGE },
            ),
            1 => (
                value(self.0, 1),
                if down { 0x2047bc } else { BLUE },
                WHITE,
                BLUE,
            ),
            11 => ("＋ 新增".into(), 0xeef3ff, BLUE, 0xeef3ff),
            16 => (
                "删除".into(),
                WHITE,
                if off { 0xc3cbd8 } else { 0xd44350 },
                WHITE,
            ),
            14 => (
                (if SendMessageW(GetDlgItem(self.0, 13), 0xd2, 0, 0) == 0 {
                    "隐藏密码"
                } else {
                    "显示密码"
                })
                .into(),
                WHITE,
                BLUE,
                WHITE,
            ),
            101 => ("收起到托盘  ↘".into(), BG, SOFT, BG),
            17 => ("取消".into(), WHITE, SOFT, EDGE),
            19 => {
                let idx = SendMessageW(GetDlgItem(self.0, 15), 0x147, 0, 0) as usize;
                let k = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
                    .chars()
                    .nth(idx)
                    .unwrap_or('A');
                (format!("左 Win  +  {k}     ﹀"), WHITE, INK, EDGE)
            }
            _ => (value(self.0, id as i32), BG, BLUE, 0xe6ebf5),
        };
        self.box_(
            r,
            if down && id != 1 { 0xdfe8fc } else { bg },
            if d.state & 16 != 0 { BLUE } else { edge },
            8,
        );
        self.text(
            r,
            &label,
            if id >= 20 && id != 101 || id == 14 {
                6
            } else {
                7
            },
            matches!(id, 1 | 11),
            fg,
            true,
        );
    }
}

unsafe extern "system" fn dialog(h: H, m: u32, w: usize, l: H) -> H {
    match m {
        0x14 => return 1,
        15 => {
            let mut p = [0u64; 12];
            let dc = BeginPaint(h, &mut p);
            let n = SaveDC(dc);
            Canvas(h, dc).paint();
            RestoreDC(dc, n);
            EndPaint(h, &mut p);
            return 1;
        }
        0x2b => {
            let d = &*(l as *const Draw);
            let n = SaveDC(d.dc);
            Canvas(h, d.dc).draw(d);
            RestoreDC(d.dc, n);
            return 1;
        }
        0x138 | 0x133 | 0x134 => {
            let bg = if GetDlgCtrlID(l) == 18 { BG } else { WHITE };
            SetTextColor(w as H, rgb(if bg == BG { SOFT } else { INK }));
            SetBkColor(w as H, rgb(bg));
            SetDCBrushColor(w as H, rgb(bg));
            return GetStockObject(18);
        }
        0x20 if GetParent(w as H) == h
            && matches!(GetDlgCtrlID(w as H), 1 | 11 | 14 | 16 | 17 | 19..=22 | 101) =>
        {
            SetCursor(LoadCursorW(0, 32649));
            return 1;
        }
        0x111 if matches!(w >> 16, 0x100 | 0x200) => {
            InvalidateRect(h, 0, 0);
        }
        _ => (),
    }
    if m == 0x110 {
        return 1;
    }
    if m == 0x10 || (m == 0x111 && w == 2) {
        PostMessageW(WINDOW.get(), ACTION, 101, 0);
        return 1;
    }
    if m == 0x111 && (w == 1 || l != 0 && (w >> 16 == 0 || w == 0x1000a)) {
        PostMessageW(WINDOW.get(), ACTION, w & 65535, 0);
        return 1;
    }
    if m == 6 && w & 65535 == 0 {
        mask(h, true);
    }
    0
}
unsafe fn mask(h: H, hide: bool) {
    let e = GetDlgItem(h, 13);
    SendMessageW(e, 0xcc, if hide { 0x25cf } else { 0 }, 0);
    InvalidateRect(e, 0, 1);
    InvalidateRect(GetDlgItem(h, 14), 0, 1);
}
unsafe fn manager() -> Result<H, String> {
    // Standard dialog template, positions are in font-relative dialog units.
    let controls = [
        (0x83, 0x210151, 10, 20, 75, 162, 136, ""),
        (0x80, 0x1000b, 23, 24, 221, 74, 19, "↑   上移"),
        (0x80, 0x1000b, 24, 104, 221, 74, 19, "↓   下移"),
        (0x81, 0x10080, 12, 219, 91, 181, 11, ""),
        (0x81, 0x100a0, 13, 219, 129, 181, 11, ""),
        (0x80, 0x1000b, 14, 363, 109, 45, 13, "显示密码"),
        (0x85, 3, 15, 1, 1, 1, 1, ""),
        (0x80, 0x1000b, 19, 212, 185, 84, 20, "选择快捷键"),
        (0x80, 0x1000b, 11, 135, 48, 43, 16, "新增"),
        (0x80, 0x1000b, 16, 371, 48, 37, 16, "删除"),
        (0x80, 0x1000b, 1, 340, 221, 68, 19, "保存"),
        (0x80, 0x1000b, 17, 286, 221, 47, 19, "取消"),
        (0x80, 0x1000b, 20, 253, 149, 44, 14, "%YYYY%"),
        (0x80, 0x1000b, 21, 301, 149, 38, 14, "%MM%"),
        (0x80, 0x1000b, 22, 343, 149, 38, 14, "%DD%"),
        (0x82, 0x4080, 18, 16, 253, 263, 12, ""),
        (0x80, 0x1000b, 101, 350, 12, 72, 18, "收起到托盘"),
    ];
    let mut t = vec![
        0x08c8u16,
        0x82ca,
        0,
        0,
        controls.len() as u16,
        0,
        0,
        436,
        270,
        0,
        0,
    ];
    t.extend(wide("RustPaste   ·   密码与快捷键"));
    t.push(10);
    t.extend(wide("Microsoft YaHei UI"));
    for (class, style, id, x, y, cx, cy, title) in controls {
        if t.len() % 2 != 0 {
            t.push(0)
        }
        let style = style
            | if id == 15 {
                0x40000000u32
            } else {
                0x50000000u32
            };
        t.extend([
            style as u16,
            (style >> 16) as u16,
            0,
            0,
            x,
            y,
            cx,
            cy,
            id,
            65535,
            class,
        ]);
        t.extend(wide(title));
        t.push(0);
    }
    if t.len() % 2 != 0 {
        t.push(0)
    }
    let buf: Vec<u32> = t
        .chunks_exact(2)
        .map(|p| p[0] as u32 | ((p[1] as u32) << 16))
        .collect();
    let h = CreateDialogIndirectParamW(GetModuleHandleW(null()), buf.as_ptr(), 0, dialog, 0);
    if h == 0 {
        return Err("创建管理窗口失败".into());
    }
    SendMessageW(
        GetDlgItem(h, 10),
        0x1a0,
        0,
        Canvas(h, 0).r(0, 0, 0, 18).3 as H,
    );
    for key in ('A'..='Z').chain('0'..='9') {
        SendMessageW(
            GetDlgItem(h, 15),
            0x143,
            0,
            wide(&format!("左 Win + {key}")).as_ptr() as H,
        );
    }
    Ok(h)
}

unsafe fn set(h: H, id: i32, s: &str) {
    SetWindowTextW(GetDlgItem(h, id), wide(s).as_ptr());
}
unsafe fn value(h: H, id: i32) -> String {
    let e = GetDlgItem(h, id);
    let n = GetWindowTextLengthW(e) + 1;
    let mut b = vec![0; n as usize];
    let len = GetWindowTextW(e, b.as_mut_ptr(), n);
    String::from_utf16_lossy(&b[..len as usize])
}
unsafe fn form(h: H, doc: &Doc, sel: Option<usize>) {
    mask(h, true);
    let list = GetDlgItem(h, 10);
    SendMessageW(list, 0x184, 0, 0);
    for (pos, &id) in doc.ids.iter().enumerate() {
        let (k, name, _) = doc.item(id);
        let label = if name.is_empty() {
            format!("条目 {id:03}")
        } else {
            name.to_string()
        };
        let line = format!("Win + {}\t{}", &k[6..], label);
        SendMessageW(list, 0x180, 0, wide(&line).as_ptr() as H);
        if Some(id) == sel {
            SendMessageW(list, 0x186, pos, 0);
        }
    }
    let (k, name, v) = sel.map(|id| doc.item(id)).unwrap_or(("L-Win+A", "", ""));
    set(h, 12, name);
    set(h, 13, v);
    let idx = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
        .find(k[6..].to_ascii_uppercase().as_str())
        .unwrap_or(0);
    SendMessageW(GetDlgItem(h, 15), 0x14e, idx, 0);
    EnableWindow(GetDlgItem(h, 16), sel.is_some() as i32);
    let pos = doc.ids.iter().position(|id| Some(*id) == sel);
    EnableWindow(GetDlgItem(h, 23), pos.is_some_and(|p| p > 0) as i32);
    EnableWindow(
        GetDlgItem(h, 24),
        pos.is_some_and(|p| p + 1 < doc.ids.len()) as i32,
    );
    InvalidateRect(h, 0, 0);
    InvalidateRect(GetDlgItem(h, 19), 0, 1);
    set(
        h,
        1,
        if sel.is_some() {
            "保存修改"
        } else {
            "保存密码"
        },
    );
    set(
        h,
        18,
        &format!(
            "{} 条密码   ·   {}",
            doc.ids.len(),
            doc.path.file_name().unwrap().to_string_lossy()
        ),
    );
}
unsafe fn values(h: H) -> (String, String, String) {
    let pos = SendMessageW(GetDlgItem(h, 15), 0x147, 0, 0) as usize;
    let k = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
        .chars()
        .nth(pos)
        .unwrap_or('A');
    (format!("L-Win+{k}"), value(h, 12), value(h, 13))
}
unsafe fn discard(h: H, d: &Doc, sel: Option<usize>) -> bool {
    let (k, n, b) = values(h);
    let dirty = if let Some(id) = sel {
        d.item(id) != (k.as_str(), n.as_str(), b.as_str())
    } else {
        !n.is_empty() || !b.is_empty()
    };
    !dirty
        || MessageBoxW(
            h,
            wide("放弃尚未保存的修改？").as_ptr(),
            wide("RustPaste").as_ptr(),
            0x134,
        ) == 6
}
unsafe fn edit(h: H, d: &mut Doc, sel: &mut Option<usize>, a: usize) -> Result<(), String> {
    let list = GetDlgItem(h, 10);
    match a {
        23 | 24 => {
            let Some(i) = d.ids.iter().position(|id| Some(*id) == *sel) else {
                return Ok(());
            };
            let Some(j) = i
                .checked_add_signed(if a == 23 { -1 } else { 1 })
                .filter(|&j| j < d.ids.len())
            else {
                return Ok(());
            };
            let (k, n, b) = values(h);
            if d.item(d.ids[i]) != (k.as_str(), n.as_str(), b.as_str()) {
                return Err("请先保存或取消当前编辑，再调整顺序。".into());
            }
            d.reorder(i, j)?;
        }
        100 => {
            ShowWindow(h, 9);
            SetForegroundWindow(h);
            return Ok(());
        }
        14 => {
            mask(h, SendMessageW(GetDlgItem(h, 13), 0xd2, 0, 0) == 0);
            return Ok(());
        }
        10 | 11 | 101 => {
            let pos = SendMessageW(list, 0x188, 0, 0) as usize;
            if !discard(h, d, *sel) {
                SendMessageW(
                    list,
                    0x186,
                    d.ids
                        .iter()
                        .position(|i| Some(*i) == *sel)
                        .unwrap_or(usize::MAX),
                    0,
                );
                return Ok(());
            }
            *sel = if a == 10 {
                d.ids.get(pos).copied()
            } else {
                None
            };
            if a == 101 {
                ShowWindow(h, 0);
            }
        }
        17 => {}
        19 => {
            let popup = CreatePopupMenu();
            let mut r = R::default();
            GetWindowRect(GetDlgItem(h, 19), &mut r);
            let cur = SendMessageW(GetDlgItem(h, 15), 0x147, 0, 0) as usize;
            for (i, k) in ('A'..='Z').chain('0'..='9').enumerate() {
                AppendMenuW(
                    popup,
                    (if i > 0 && i % 12 == 0 { 0x20 } else { 0 }) | (if i == cur { 8 } else { 0 }),
                    i + 1,
                    wide(&format!("左 Win + {k}")).as_ptr(),
                );
            }
            let n = TrackPopupMenu(popup, 0x182, r.0, r.3, 0, h, 0);
            DestroyMenu(popup);
            if n > 0 {
                SendMessageW(GetDlgItem(h, 15), 0x14e, (n - 1) as usize, 0);
                InvalidateRect(GetDlgItem(h, 19), 0, 1);
            }
            return Ok(());
        }
        20..=22 => {
            let e = GetDlgItem(h, 13);
            SetFocus(e);
            SendMessageW(e, 0xc2, 1, wide(&value(h, a as i32)).as_ptr() as H);
            return Ok(());
        }
        1 => {
            let (key, name, body) = values(h);
            if name.trim().is_empty() || body.is_empty() {
                return Err("请填写菜单名称和密码。".into());
            }
            if d.ids.iter().any(|&i| {
                Some(i) != *sel && {
                    let (k, n, _) = d.item(i);
                    k == key && n == name
                }
            }) {
                return Err("该快捷键下已有同名条目，请换一个菜单名称。".into());
            }
            d.change(*sel, &key, &name, &body)?;
            if sel.is_none() {
                *sel = d.ids.last().copied()
            }
        }
        16 => {
            if let Some(id) = *sel {
                let (k, n, _) = d.item(id);
                if MessageBoxW(
                    h,
                    wide(&format!("确定删除「{n}」？\n删除后立即生效。")).as_ptr(),
                    wide("删除密码").as_ptr(),
                    0x134,
                ) != 6
                {
                    return Ok(());
                }
                let k = k.to_string();
                d.change(Some(id), &k, "", "")?;
                *sel = None;
            }
        }
        _ => return Ok(()),
    }
    form(h, d, *sel);
    if a == 23 || a == 24 {
        set(h, 18, "排序已保存，快捷键菜单已同步")
    }
    if a == 11 {
        SetFocus(GetDlgItem(h, 12));
    }
    if a == 1 {
        set(
            h,
            18,
            &format!("已保存   ·   {} 条密码   ·   RustPaste.ini", d.ids.len()),
        )
    }
    Ok(())
}

unsafe fn run() -> Result<(), String> {
    SetProcessDPIAware();
    let mutex = CreateMutexW(0, 0, wide("Local\\RustPaste_57E6C69E").as_ptr());
    if mutex == 0 || GetLastError() == 183 {
        let existing = FindWindowW(
            wide("#32770").as_ptr(),
            wide("RustPaste   ·   密码与快捷键").as_ptr(),
        );
        if existing != 0 {
            ShowWindow(existing, 9);
            SetForegroundWindow(existing);
            return Ok(());
        }
        return Err("已有实例运行，请先从系统托盘退出旧版 RustPaste。".into());
    }
    let mut doc = Doc::load(locate()?)?;
    let module = GetModuleHandleW(null());
    let h = CreateWindowExW(
        0,
        wide("STATIC").as_ptr(),
        null(),
        0x80000000,
        0,
        0,
        0,
        0,
        0,
        0,
        module,
        0,
    );
    if h == 0 || SetWindowLongPtrW(h, -4, proc as *const () as H) == 0 {
        return Err("无法创建托盘窗口".into());
    }
    WINDOW.set(h);
    let ui = manager()?;
    let large = LoadImageW(
        module,
        1,
        1,
        GetSystemMetrics(11),
        GetSystemMetrics(12),
        0x8000,
    );
    let small = LoadImageW(
        module,
        1,
        1,
        GetSystemMetrics(49),
        GetSystemMetrics(50),
        0x8000,
    );
    if large == 0 || small == 0 {
        return Err("无法加载应用图标".into());
    }
    SendMessageW(ui, 0x80, 1, large);
    SendMessageW(ui, 0x80, 0, small);
    let mut sel = None;
    form(ui, &doc, sel);
    let mut tray: Tray = zeroed();
    tray.size = size_of::<Tray>() as u32;
    tray.hwnd = h;
    tray.id = 1;
    tray.msg = MENU;
    tray.flags = 7;
    tray.icon = small;
    let tip = wide("键贴 RustPaste · 点击管理快捷键");
    tray.tip[..tip.len()].copy_from_slice(&tip);
    if Shell_NotifyIconW(0, &mut tray) == 0 {
        return Err("系统托盘不可用".into());
    }
    let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
    let handle = SetWindowsHookExW(13, hook, module, 0);
    if handle == 0 {
        Shell_NotifyIconW(2, &mut tray);
        return Err("无法启用快捷键".into());
    }
    let mut paused = false;
    let prefs = std::env::current_exe()
        .map_err(|_| "无法定位程序")?
        .with_file_name("RustPaste.mode");
    let mut mode = match fs::read_to_string(&prefs) {
        Ok(s) => MODES
            .iter()
            .position(|v| *v == s.trim())
            .ok_or("RustPaste.mode 输出模式无效")?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(_) => return Err("无法读取 RustPaste.mode".into()),
    };
    ShowWindow(ui, 5);
    let mut msg: Msg = zeroed();
    loop {
        MASK.set(if paused {
            0
        } else {
            doc.groups.keys().fold(0, |a, &k| a | bit(k))
        });
        if GetMessageW(&mut msg, 0, 0, 0) <= 0 {
            break;
        }
        if msg.hwnd == h && msg.msg == ACTION {
            BUSY.set(true);
            if let Err(e) = edit(ui, &mut doc, &mut sel, msg.w) {
                info(&e)
            }
            BUSY.set(false);
        } else if msg.hwnd == h && msg.msg == OPEN {
            if !paused && msg.l != ui {
                if let Some(items) = doc.groups.get(&(msg.w as u32)) {
                    choose(h, msg.l, items, mode)
                }
            }
            BUSY.set(false);
        } else if msg.hwnd == h && msg.msg == CONTROL {
            BUSY.set(true);
            match menu(
                h,
                &[
                    "管理密码与快捷键",
                    if paused {
                        "恢复快捷键"
                    } else {
                        "暂停快捷键"
                    },
                    "重新加载配置",
                    "",
                    &format!("{}输入并复制", if mode == 0 { "✓ " } else { "　" }),
                    &format!("{}仅输入", if mode == 1 { "✓ " } else { "　" }),
                    &format!("{}仅复制", if mode == 2 { "✓ " } else { "　" }),
                    "",
                    "退出键贴",
                ],
            ) {
                1 => {
                    ShowWindow(ui, 9);
                    SetForegroundWindow(ui);
                }
                2 => paused = !paused,
                3 if discard(ui, &doc, sel) => match Doc::load(doc.path.clone()) {
                    Ok(new) => {
                        doc = new;
                        sel = None;
                        form(ui, &doc, sel);
                        info(&summary(&doc.groups))
                    }
                    Err(e) => info(&format!("{e}\n仍使用原配置。")),
                },
                id @ 5..=7 => {
                    let next = id - 5;
                    if fs::write(&prefs, MODES[next]).is_ok() {
                        mode = next
                    } else {
                        info("无法保存输出模式，请检查程序目录写权限。")
                    }
                }
                9 if discard(ui, &doc, sel) => break,
                _ => (),
            }
            BUSY.set(false);
        } else if msg.msg == taskbar && taskbar != 0 {
            Shell_NotifyIconW(0, &mut tray);
        } else if IsDialogMessageW(ui, &mut msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    UnhookWindowsHookEx(handle);
    Shell_NotifyIconW(2, &mut tray);
    Ok(())
}
fn main() {
    if let Err(e) = unsafe { run() } {
        info(&e)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout() {
        assert_eq!(size_of::<Tray>(), 976);
        assert_eq!(size_of::<Input>(), 40);
        assert_eq!(size_of::<Gui>(), 72);
    }
    #[test]
    fn dates() {
        assert_eq!(
            expand("x%YYYY%%MM%%DD%-%DD%@%MM%", [2028, 2, 0, 9, 0, 0, 0, 0]),
            "x20280209-09@02"
        );
        assert_eq!(
            expand("%YYYY%%MM%%DD%", [2026, 12, 0, 31, 0, 0, 0, 0]),
            "20261231"
        );
    }
    #[test]
    fn format() {
        let s="[list_text]\r\ntext_000=L-Win+A= x=y <E<N<D|\r\ntext_001=R-Win+B=<E<N<D|\r\n[list_label]\r\ntext_000=测试&1";
        let g = parse(s).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!(g[&65][0].1, "测试&&1");
        assert_eq!(g[&65][0].2, " x=y ");
        assert!(parse(&s.replace("<E<N<D|", "")).is_err());
    }
    #[test]
    fn input() {
        let v = events("A中🦀");
        assert_eq!(v.len(), 8);
        assert!(v
            .chunks(2)
            .all(|p| p[0].flags == 4 && p[1].flags == 6 && p[0].scan == p[1].scan));
    }
    #[test]
    fn clipboard_buffers() {
        unsafe {
            for day in [1, 23] {
                let s = expand("测试🦀%YYYY%-%MM%-%DD%", [2026, 4, 0, day, 0, 0, 0, 0]);
                assert!(with_clipboard_buffers(&s, |entries| {
                    for (i, name) in ["CanUploadToCloudClipboard", "CanIncludeInClipboardHistory"]
                        .iter()
                        .enumerate()
                    {
                        let (format, handle) = entries[i];
                        assert_eq!(format, RegisterClipboardFormatW(wide(name).as_ptr()));
                        let p = GlobalLock(handle);
                        assert!(!p.is_null());
                        assert_eq!(p.cast::<u32>().read(), i as u32);
                        GlobalUnlock(handle);
                    }
                    let (format, handle) = entries[2];
                    assert_eq!(format, 13);
                    let p = GlobalLock(handle);
                    assert!(!p.is_null());
                    let expected = wide(&format!("测试🦀2026-04-{day:02}"));
                    assert_eq!(
                        std::slice::from_raw_parts(p.cast::<u16>(), expected.len()),
                        expected
                    );
                    GlobalUnlock(handle);
                    true
                }));
            }
            assert!(!with_clipboard_buffers("test", |_| false));
        }
    }
    #[test]
    fn isolated_menu() {
        extern "system" {
            fn CreateDesktopW(
                name: *const u16,
                device: H,
                mode: H,
                flags: u32,
                rights: u32,
                attrs: H,
            ) -> H;
            fn SetThreadDesktop(d: H) -> i32;
            fn GetThreadDesktop(t: u32) -> H;
            fn GetCurrentThreadId() -> u32;
            fn CloseDesktop(d: H) -> i32;
            fn DestroyWindow(h: H) -> i32;
            fn SetTimer(
                h: H,
                id: usize,
                time: u32,
                callback: unsafe extern "system" fn(H, u32, usize, u32),
            ) -> usize;
            fn KillTimer(h: H, id: usize) -> i32;
            fn EndMenu() -> i32;
        }
        unsafe extern "system" fn cancel(h: H, _: u32, id: usize, _: u32) {
            KillTimer(h, id);
            EndMenu();
        }
        unsafe {
            let prev = GetThreadDesktop(GetCurrentThreadId());
            let desktop = CreateDesktopW(
                wide(&format!("RustPasteTest{}", std::process::id())).as_ptr(),
                0,
                0,
                0,
                0x1ff,
                0,
            );
            assert!(desktop != 0 && SetThreadDesktop(desktop) != 0);
            let h = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                0x80000000,
                0,
                0,
                0,
                0,
                0,
                0,
                GetModuleHandleW(null()),
                0,
            );
            assert_ne!(h, 0);
            assert_ne!(SetWindowLongPtrW(h, -4, proc as *const () as H), 0);
            assert_ne!(SetTimer(h, 1, 100, cancel), 0);
            assert_eq!(menu(h, &["测试一", "测试二"]), 0);
            let ui = manager().unwrap();
            let dir = std::env::temp_dir().join(format!("RustPaste-ui-{}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            let path = dir.join("RustPaste.ini");
            let mut doc = Doc::load(path.clone()).unwrap();
            let mut sel = None;
            form(ui, &doc, sel);
            assert_eq!(SendMessageW(GetDlgItem(ui, 15), 0x146, 0, 0), 36);
            set(ui, 12, "开发测试");
            set(ui, 13, "Demo%DD%");
            edit(ui, &mut doc, &mut sel, 1).unwrap();
            assert_eq!(sel, Some(0));
            assert_eq!(SendMessageW(GetDlgItem(ui, 10), 0x18b, 0, 0), 1);
            assert_ne!(SendMessageW(GetDlgItem(ui, 13), 0xd2, 0, 0), 0);
            set(ui, 13, "discard");
            edit(ui, &mut doc, &mut sel, 17).unwrap();
            assert_eq!(value(ui, 13), "Demo%DD%");
            SendMessageW(GetDlgItem(ui, 15), 0x14e, 18, 0);
            set(ui, 13, "Demo2=%MM%");
            edit(ui, &mut doc, &mut sel, 1).unwrap();
            assert_eq!(
                Doc::load(path.clone()).unwrap().item(0),
                ("L-Win+S", "开发测试", "Demo2=%MM%")
            );
            doc.change(sel, "L-Win+S", "", "").unwrap();
            assert!(Doc::load(path.clone()).unwrap().groups.is_empty());
            fs::remove_file(path).unwrap();
            fs::remove_dir(dir).unwrap();
            DestroyWindow(ui);
            DestroyWindow(h);
            assert_ne!(SetThreadDesktop(prev), 0);
            CloseDesktop(desktop);
        }
    }
    #[test]
    fn source_preserved() {
        let dir = std::env::temp_dir().join(format!("RustPaste-ini-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let src = dir.join("QuickTextPaste.ini");
        fs::write(&src, EMPTY).unwrap();
        let mut doc = Doc::load(src.clone()).unwrap();
        doc.change(None, "L-Win+A", "名字", "a=b").unwrap();
        doc.change(None, "L-Win+A", "名字2", "d").unwrap();
        assert_eq!(doc.groups[&65].len(), 2);
        doc.reorder(1, 0).unwrap();
        doc = Doc::load(doc.path.clone()).unwrap();
        assert_eq!(doc.ids, vec![1, 0]);
        assert_eq!(doc.groups[&65][0].1, "名字2");
        doc.change(None, "L-Win+S", "测试", "demo").unwrap();
        assert_eq!(doc.ids, vec![1, 0, 2]);
        doc.reorder(0, 2).unwrap();
        assert_eq!(doc.groups[&65][0].1, "名字");
        assert_eq!(fs::read_to_string(&src).unwrap(), EMPTY);
        fs::write(&doc.path, EMPTY).unwrap();
        assert!(doc.change(Some(0), "L-Win+A", "名称", "x").is_err());
        assert_eq!(fs::read_to_string(&doc.path).unwrap(), EMPTY);
        fs::remove_file(src).unwrap();
        fs::remove_file(doc.path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn utf16_import() {
        let path =
            std::env::temp_dir().join(format!("RustPaste-import-{}.ini", std::process::id()));
        let demo = "[list_text]\r\ntext_000=L-Win+J=demo%MM%<E<N<D|\r\ntext_001=L-Win+J=<E<N<D|\r\n[list_label]\r\ntext_000=示例\r\n";
        let bytes: Vec<u8> = std::iter::once(0xfeffu16)
            .chain(demo.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect();
        fs::write(&path, bytes).unwrap();
        let g = read(&path).unwrap();
        let doc = Doc::load(path.clone()).unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(doc.ids, vec![0]);
        assert_eq!(g[&74][0].1, "示例");
        assert_eq!(expand(&g[&74][0].2, [2030, 3, 0, 4, 0, 0, 0, 0]), "demo03");
    }
    #[test]
    fn invalid_encoding() {
        assert!(decode(&[255, 254, 0]).is_err());
        assert!(decode(&[255, 254, 0, 216]).is_err());
    }
}
