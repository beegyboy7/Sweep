use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::UNIX_EPOCH;

pub const DUPLICATES_FOLDER: &str = "Дубликаты";
pub const UNDO_LOG_NAME: &str = ".last_sort_log.json";
const CHUNK_SIZE: usize = 65_536;
const QUICK_HASH_BYTES: u64 = 65_536;

const IGNORED_EXTENSIONS: &[&str] = &["crdownload", "part", "tmp", "opdownload", "download"];
const IGNORED_NAMES: &[&str] = &["desktop.ini", ".ds_store", "thumbs.db", ".last_sort_log.json"];

#[derive(Debug, Clone)]
pub enum WorkerEvent {
    Log(String),
    Progress(f32),
    Done,
}

#[derive(Debug, Serialize, Deserialize)]
struct MoveRecord {
    src: String,
    dst: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct UndoLog {
    timestamp: String,
    moves: Vec<MoveRecord>,
}

fn send_log(tx: Option<&Sender<WorkerEvent>>, msg: impl Into<String>) {
    let text = msg.into();
    if let Some(sender) = tx {
        let _ = sender.send(WorkerEvent::Log(text));
    } else {
        println!("{text}");
    }
}

fn send_progress(tx: Option<&Sender<WorkerEvent>>, value: f32) {
    if let Some(sender) = tx {
        let _ = sender.send(WorkerEvent::Progress(value.clamp(0.0, 1.0)));
    }
}

pub fn format_size(bytes: u64) -> String {
    let units = ["Б", "КБ", "МБ", "ГБ", "ТБ"];
    let mut val = bytes as f64;
    for (i, unit) in units.iter().enumerate() {
        if val < 1024.0 || i == units.len() - 1 {
            return if i == 0 {
                format!("{bytes} {unit}")
            } else {
                format!("{val:.1} {unit}")
            };
        }
        val /= 1024.0;
    }
    format!("{val:.1} ТБ")
}

pub fn default_downloads_dir() -> PathBuf {
    dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn detect_category(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "svg" | "bmp" | "ico" | "heic" | "heif"
        | "tiff" | "tif" | "psd" => "Изображения",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "flv" | "m4v" => "Видео",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "opus" => "Аудио",
        "pdf" | "doc" | "docx" | "txt" | "rtf" | "odt" | "md" | "xls" | "xlsx" | "csv"
        | "ods" | "ppt" | "pptx" | "epub" | "djvu" => "Документы",
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "zst" => "Архивы",
        "exe" | "msi" | "dmg" | "pkg" | "deb" | "rpm" | "appimage" | "iso" | "apk" => "Установщики",
        "py" | "rs" | "toml" | "js" | "ts" | "jsx" | "tsx" | "html" | "css" | "json" | "xml"
        | "sql" | "yaml" | "yml" | "ini" | "sh" | "bat" | "ps1" => "Код_и_данные",
        "ttf" | "otf" | "woff" | "woff2" => "Шрифты",
        _ => "Другое",
    }
}

pub fn is_ignorable(path: &Path) -> bool {
    if !path.is_file() {
        return true;
    }

    // Never move/scan the running executable itself
    if let Ok(exe) = std::env::current_exe() {
        if let (Ok(a), Ok(b)) = (fs::canonicalize(path), fs::canonicalize(exe)) {
            if a == b {
                return true;
            }
        }
    }

    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let name_lower = name.to_ascii_lowercase();
    if name.starts_with('.') || IGNORED_NAMES.contains(&name_lower.as_str()) {
        return true;
    }

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        if IGNORED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()) {
            return true;
        }
    }

    false
}

pub fn unique_destination(dest_dir: &Path, filename: &str) -> PathBuf {
    let candidate = dest_dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }

    let file_path = Path::new(filename);
    let stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    let mut counter = 1u32;
    loop {
        let next = dest_dir.join(format!("{stem} ({counter}){ext}"));
        if !next.exists() {
            return next;
        }
        counter += 1;
    }
}

fn move_file_safe(src: &Path, dst: &Path) -> io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Fallback for cross-drive moves
            fs::copy(src, dst)?;
            fs::remove_file(src)?;
            Ok(())
        }
    }
}

pub fn folder_root_stats(target_dir: &Path) -> (usize, u64) {
    let Ok(entries) = fs::read_dir(target_dir) else {
        return (0, 0);
    };
    let mut count = 0usize;
    let mut total = 0u64;
    for entry in entries.flatten() {
        let path = entry.path();
        if is_ignorable(&path) {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            total += meta.len();
            count += 1;
        }
    }
    (count, total)
}

pub fn organize_folder(
    target_dir: &Path,
    apply_changes: bool,
    quiet_if_empty: bool,
    tx: Option<&Sender<WorkerEvent>>,
) -> usize {
    if !target_dir.exists() || !target_dir.is_dir() {
        send_log(tx, format!("Ошибка: папка не найдена: {}", target_dir.display()));
        return 0;
    }

    let mut entries: Vec<PathBuf> = match fs::read_dir(target_dir) {
        Ok(rd) => rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| !is_ignorable(p))
            .collect(),
        Err(err) => {
            send_log(tx, format!("Ошибка чтения папки: {err}"));
            return 0;
        }
    };

    entries.sort_by_key(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_lowercase()
    });

    if entries.is_empty() {
        if !quiet_if_empty {
            send_log(
                tx,
                "В папке нет файлов для сортировки (временные и системные файлы пропущены).",
            );
        }
        send_progress(tx, 1.0);
        return 0;
    }

    let mode = if apply_changes {
        "СОРТИРОВКА"
    } else {
        "ПРЕДПРОСМОТР (файлы не перемещены)"
    };
    send_log(tx, format!("\n=== {mode}: {} ===", target_dir.display()));

    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut recorded: Vec<MoveRecord> = Vec::new();
    let total = entries.len();

    for (idx, src) in entries.iter().enumerate() {
        let filename = src
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file");
        let category = detect_category(src);
        let dest_dir = target_dir.join(category);
        let dst = unique_destination(&dest_dir, filename);

        if apply_changes {
            if let Err(err) = fs::create_dir_all(&dest_dir) {
                send_log(tx, format!("[ОШИБКА] не удалось создать {category}: {err}"));
                continue;
            }
            let final_dst = unique_destination(&dest_dir, filename);
            match move_file_safe(src, &final_dst) {
                Ok(()) => {
                    let dst_name = final_dst
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(filename);
                    recorded.push(MoveRecord {
                        src: src.to_string_lossy().into_owned(),
                        dst: final_dst.to_string_lossy().into_owned(),
                    });
                    *counts.entry(category).or_insert(0) += 1;
                    send_log(tx, format!("[OK] {filename} -> {category}/{dst_name}"));
                }
                Err(err) => {
                    send_log(tx, format!("[ПРОПУЩЕНО] {filename}: {err}"));
                }
            }
        } else {
            let dst_name = dst
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(filename);
            *counts.entry(category).or_insert(0) += 1;
            send_log(tx, format!("[->] {filename} -> {category}/{dst_name}"));
        }

        send_progress(tx, (idx + 1) as f32 / total as f32);
    }

    if apply_changes && !recorded.is_empty() {
        let log_path = target_dir.join(UNDO_LOG_NAME);
        let payload = UndoLog {
            timestamp: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            moves: recorded,
        };
        if let Ok(json) = serde_json::to_string_pretty(&payload) {
            if let Err(err) = fs::write(log_path, json) {
                send_log(tx, format!("[!] Не удалось сохранить журнал отката: {err}"));
            }
        }
    }

    send_log(tx, "\nИтого по категориям:");
    for (cat, count) in counts {
        send_log(tx, format!("  {cat}: {count}"));
    }
    if !apply_changes {
        send_log(
            tx,
            "\nЧтобы переместить файлы, нажмите «Отсортировать» / «Sort Now» или запустите с --apply.",
        );
    }

    total
}

pub fn undo_last_sort(target_dir: &Path, tx: Option<&Sender<WorkerEvent>>) -> usize {
    let log_path = target_dir.join(UNDO_LOG_NAME);
    if !log_path.exists() {
        send_log(tx, "Журнал последней сортировки не найден — откатывать нечего.");
        send_progress(tx, 1.0);
        return 0;
    }

    let content = match fs::read_to_string(&log_path) {
        Ok(c) => c,
        Err(err) => {
            send_log(tx, format!("Не удалось прочитать журнал отката: {err}"));
            return 0;
        }
    };
    let payload: UndoLog = match serde_json::from_str(&content) {
        Ok(p) => p,
        Err(err) => {
            send_log(tx, format!("Повреждён журнал отката: {err}"));
            return 0;
        }
    };

    if payload.moves.is_empty() {
        send_log(tx, "Журнал отката пуст.");
        return 0;
    }

    send_log(tx, format!("\n=== ОТКАТ сортировки от {} ===", payload.timestamp));
    let total = payload.moves.len();
    let mut restored = 0usize;
    let mut touched_dirs: Vec<PathBuf> = Vec::new();

    for (idx, item) in payload.moves.iter().rev().enumerate() {
        let src = PathBuf::from(&item.src);
        let dst = PathBuf::from(&item.dst);
        let dst_name = dst.file_name().and_then(|n| n.to_str()).unwrap_or("file");

        if !dst.exists() {
            send_log(tx, format!("[ПРОПУЩЕНО] уже отсутствует: {dst_name}"));
        } else if let (Some(parent), Some(orig_name)) =
            (src.parent(), src.file_name().and_then(|n| n.to_str()))
        {
            let target_path = unique_destination(parent, orig_name);
            match move_file_safe(&dst, &target_path) {
                Ok(()) => {
                    if let Some(dir) = dst.parent() {
                        touched_dirs.push(dir.to_path_buf());
                    }
                    restored += 1;
                    let target_name = target_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(orig_name);
                    send_log(tx, format!("[ВОЗВРАЩЁН] {dst_name} -> {target_name}"));
                }
                Err(err) => {
                    send_log(tx, format!("[ОШИБКА] {dst_name}: {err}"));
                }
            }
        }
        send_progress(tx, (idx + 1) as f32 / total as f32);
    }

    for folder in touched_dirs {
        if folder != target_dir && folder.exists() {
            let is_empty = fs::read_dir(&folder)
                .map(|mut rd| rd.next().is_none())
                .unwrap_or(false);
            if is_empty {
                let _ = fs::remove_dir(&folder);
            }
        }
    }

    let _ = fs::remove_file(log_path);
    send_log(tx, format!("\nГотово: возвращено файлов — {restored}."));
    restored
}

fn collect_files_recursive(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Ok(rel) = path.strip_prefix(root) {
                let skip_dup = rel.components().any(|c| match c {
                    Component::Normal(s) => s == DUPLICATES_FOLDER,
                    _ => false,
                });
                if skip_dup {
                    continue;
                }
            }
            collect_files_recursive(&path, root, out);
        } else if !is_ignorable(&path) {
            out.push(path);
        }
    }
}

fn quick_hash_file(path: &Path) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut handle = file.take(QUICK_HASH_BYTES);
    let mut buf = Vec::new();
    handle.read_to_end(&mut buf)?;
    let mut hasher = Sha256::new();
    hasher.update(&buf);
    Ok(hasher.finalize().to_vec())
}

fn sha256_file(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; CHUNK_SIZE];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_vec())
}

fn file_mtime_secs(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn find_duplicates(
    target_dir: &Path,
    move_to_folder: bool,
    tx: Option<&Sender<WorkerEvent>>,
) -> usize {
    if !target_dir.exists() || !target_dir.is_dir() {
        send_log(tx, format!("Ошибка: папка не найдена: {}", target_dir.display()));
        return 0;
    }

    let mut all_files = Vec::new();
    collect_files_recursive(target_dir, target_dir, &mut all_files);

    let mut size_groups: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for path in all_files {
        if let Ok(meta) = fs::metadata(&path) {
            let size = meta.len();
            if size > 0 {
                size_groups.entry(size).or_default().push(path);
            }
        }
    }

    let candidates: Vec<(u64, Vec<PathBuf>)> = size_groups
        .into_iter()
        .filter(|(_, files)| files.len() >= 2)
        .collect();

    let total_candidates: usize = candidates.iter().map(|(_, f)| f.len()).sum::<usize>().max(1);
    let mut processed = 0usize;
    let mut dup_groups: Vec<(u64, Vec<PathBuf>)> = Vec::new();

    for (size, files) in candidates {
        // Stage 1: fast 64 KB partial hash
        let mut partial_map: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
        for f in files {
            if let Ok(h) = quick_hash_file(&f) {
                partial_map.entry(h).or_default().push(f);
            }
            processed += 1;
            send_progress(tx, (processed as f32 / total_candidates as f32) * 0.95);
        }

        // Stage 2: full SHA-256 only for partial collisions
        for group in partial_map.into_values() {
            if group.len() < 2 {
                continue;
            }
            let mut full_map: HashMap<Vec<u8>, Vec<PathBuf>> = HashMap::new();
            for f in group {
                if let Ok(h) = sha256_file(&f) {
                    full_map.entry(h).or_default().push(f);
                }
            }
            for mut dup in full_map.into_values() {
                if dup.len() > 1 {
                    dup.sort_by_key(|p| file_mtime_secs(p));
                    dup_groups.push((size, dup));
                }
            }
        }
    }

    send_progress(tx, 1.0);

    if dup_groups.is_empty() {
        send_log(tx, "\nДубликаты не найдены.");
        return 0;
    }

    let wasted: u64 = dup_groups
        .iter()
        .map(|(size, group)| size * (group.len() as u64 - 1))
        .sum();
    send_log(tx, format!("\nНайдено групп дубликатов: {}", dup_groups.len()));
    send_log(
        tx,
        format!("Потенциально можно освободить: {}\n", format_size(wasted)),
    );

    let dup_dir = target_dir.join(DUPLICATES_FOLDER);
    for (idx, (size, group)) in dup_groups.iter().enumerate() {
        send_log(tx, format!("Группа {} ({}):", idx + 1, format_size(*size)));
        let keep_rel = group[0].strip_prefix(target_dir).unwrap_or(&group[0]);
        send_log(tx, format!("  [оставить] {}", keep_rel.display()));

        for dup in &group[1..] {
            let rel = dup.strip_prefix(target_dir).unwrap_or(dup);
            if move_to_folder {
                let _ = fs::create_dir_all(&dup_dir);
                let name = dup.file_name().and_then(|n| n.to_str()).unwrap_or("dup");
                let dst = unique_destination(&dup_dir, name);
                match move_file_safe(dup, &dst) {
                    Ok(()) => {
                        let dst_name = dst.file_name().and_then(|n| n.to_str()).unwrap_or(name);
                        send_log(
                            tx,
                            format!(
                                "  [перемещён] {} -> {DUPLICATES_FOLDER}/{dst_name}",
                                rel.display()
                            ),
                        );
                    }
                    Err(err) => {
                        send_log(tx, format!("  [ОШИБКА] {}: {err}", rel.display()));
                    }
                }
            } else {
                send_log(tx, format!("  [дубликат] {}", rel.display()));
            }
        }
        send_log(tx, "");
    }

    dup_groups.len()
}

pub fn find_large_files(
    target_dir: &Path,
    min_mb: f64,
    limit: usize,
    tx: Option<&Sender<WorkerEvent>>,
) {
    if !target_dir.exists() || !target_dir.is_dir() {
        send_log(tx, format!("Ошибка: папка не найдена: {}", target_dir.display()));
        return;
    }

    let min_bytes = (min_mb * 1024.0 * 1024.0) as u64;
    let mut all_files = Vec::new();
    collect_files_recursive(target_dir, target_dir, &mut all_files);

    let mut found: Vec<(u64, u64, PathBuf)> = Vec::new();
    for path in all_files {
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() >= min_bytes {
                found.push((meta.len(), file_mtime_secs(&path), path));
            }
        }
    }

    send_progress(tx, 1.0);

    if found.is_empty() {
        send_log(tx, format!("\nФайлов крупнее {min_mb:.0} МБ не найдено."));
        return;
    }

    found.sort_by(|a, b| b.0.cmp(&a.0));
    send_log(
        tx,
        format!("\nКрупные файлы (>= {min_mb:.0} МБ) в {}:\n", target_dir.display()),
    );

    for (size, mtime, path) in found.iter().take(limit) {
        let dt: DateTime<Local> = DateTime::from(UNIX_EPOCH + std::time::Duration::from_secs(*mtime));
        let rel = path.strip_prefix(target_dir).unwrap_or(path);
        send_log(
            tx,
            format!(
                "  {:>10}  |  {}  |  {}",
                format_size(*size),
                dt.format("%Y-%m-%d"),
                rel.display()
            ),
        );
    }

    if found.len() > limit {
        send_log(tx, format!("\n...и ещё {} файлов.", found.len() - limit));
    }
}