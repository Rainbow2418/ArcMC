use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CrashAnalysis {
    pub category: String,
    pub title: String,
    pub summary: String,
    pub suggestions: Vec<String>,
    pub evidence: Vec<String>,
    pub report_path: Option<String>,
    pub quick_action: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CrashInput {
    pub game_dir: PathBuf,
    pub started_at: Option<SystemTime>,
    pub tail_lines: Vec<String>,
    pub required_java_major: u32,
    pub max_memory_mb: u64,
    pub exit_code: Option<i32>,
}

fn find_newest_matching(
    dir: &Path,
    started_at: Option<SystemTime>,
    predicate: impl Fn(&str) -> bool,
) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let min_time = started_at.map(|t| t.checked_sub(Duration::from_secs(2)).unwrap_or(t));
    let mut best: Option<(SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !predicate(name) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        if let Some(cutoff) = min_time {
            if modified < cutoff {
                continue;
            }
        }
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, p)| p)
}

pub fn find_latest_report(game_dir: &Path, started_at: Option<SystemTime>) -> Option<PathBuf> {
    let cr_dir = game_dir.join("crash-reports");
    if let Some(p) = find_newest_matching(&cr_dir, started_at, |name| {
        name.to_ascii_lowercase().ends_with(".txt")
    }) {
        return Some(p);
    }
    find_newest_matching(game_dir, started_at, |name| {
        let lower = name.to_ascii_lowercase();
        lower.starts_with("hs_err_pid") && lower.ends_with(".log")
    })
}

fn read_head_and_tail_lossy(path: &Path, head_lines: usize, tail_lines: usize) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    if lines.len() <= head_lines + tail_lines {
        lines
    } else {
        let mut out = Vec::with_capacity(head_lines + tail_lines);
        out.extend_from_slice(&lines[..head_lines]);
        out.extend_from_slice(&lines[lines.len() - tail_lines..]);
        out
    }
}

fn read_text_lossy(path: &Path, max_tail_lines: usize) -> Vec<String> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    let lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    if lines.len() > max_tail_lines {
        lines[lines.len() - max_tail_lines..].to_vec()
    } else {
        lines
    }
}

fn collect_evidence(lines: &[String], keywords: &[&str], limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in lines {
        let lower = line.to_ascii_lowercase();
        if keywords.iter().any(|k| lower.contains(&k.to_ascii_lowercase())) {
            let trimmed = line.trim();
            if !trimmed.is_empty() && !out.iter().any(|x: &String| x == trimmed) {
                out.push(trimmed.chars().take(240).collect());
                if out.len() >= limit {
                    break;
                }
            }
        }
    }
    out
}

pub fn analyze_crash(input: &CrashInput) -> CrashAnalysis {
    let report_path_buf = find_latest_report(&input.game_dir, input.started_at);
    let report_path = report_path_buf
        .as_ref()
        .map(|p| p.to_string_lossy().to_string());

    let mut combined: Vec<String> = Vec::new();
    if let Some(p) = &report_path_buf {
        combined.extend(read_head_and_tail_lossy(p, 250, 150));
    }
    if !input.tail_lines.is_empty() {
        combined.extend(input.tail_lines.iter().cloned());
    } else {
        let latest_log = input.game_dir.join("logs").join("latest.log");
        if latest_log.exists() {
            combined.extend(read_text_lossy(&latest_log, 200));
        }
    }

    let joined = combined.join("\n");
    let lower = joined.to_ascii_lowercase();

    // 1. Java version mismatch
    if lower.contains("unsupportedclassversionerror")
        || lower.contains("has been compiled by a more recent version of the java runtime")
    {
        let required_from_log = Regex::new(r"class file version (\d+)")
            .ok()
            .and_then(|re| re.captures(&joined))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<u32>().ok())
            .map(|cf| cf.saturating_sub(44))
            .filter(|v| *v >= 8);
        let needed = required_from_log.unwrap_or(input.required_java_major);
        let evidence = collect_evidence(
            &combined,
            &["UnsupportedClassVersionError", "class file version"],
            4,
        );
        return CrashAnalysis {
            category: "java_version".into(),
            title: format!("Java 版本不匹配（需要 Java {needed}）"),
            summary: format!(
                "当前启动使用的 Java 版本过低，目标游戏或 Mod 编译要求至少 Java {needed}。"
            ),
            suggestions: vec![
                format!("安装 64 位 Java {needed}（如 Eclipse Temurin / Oracle JDK {needed}）"),
                "在「全局设置」中点击「重新扫描本机 Java」并开启自动匹配，或在版本独立设置中指定对应 Java".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_settings_java".into()),
        };
    }

    // 2. OutOfMemoryError
    if lower.contains("outofmemoryerror") {
        let is_metaspace = lower.contains("metaspace");
        let evidence = collect_evidence(&combined, &["OutOfMemoryError", "Caused by:"], 4);
        let next_ram = (input.max_memory_mb + 2048).min(8192);
        return CrashAnalysis {
            category: "oom".into(),
            title: if is_metaspace {
                "JVM 元空间内存溢出（Metaspace OOM）".into()
            } else {
                "游戏内存不足（OutOfMemoryError）".into()
            },
            summary: format!(
                "当前分配的最大内存为 {} MB，在加载 Mod、高清资源包或渲染区块时已耗尽。",
                input.max_memory_mb
            ),
            suggestions: vec![
                format!("在「全局设置」或该版本独立设置中将最大内存提升至约 {next_ram} MB"),
                "关闭后台占用内存较大的浏览器或其他程序，或减少高清材质/视距设置".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_settings_memory".into()),
        };
    }

    // 3. Duplicate mods
    if lower.contains("duplicatemodsfoundexception")
        || lower.contains("duplicate mod")
        || lower.contains("found duplicate mods")
    {
        let evidence = collect_evidence(
            &combined,
            &["DuplicateModsFoundException", "duplicate mod", "duplicate"],
            5,
        );
        return CrashAnalysis {
            category: "duplicate_mod".into(),
            title: "检测到重复安装的 Mod".into(),
            summary: "mods 目录中存在两个或多个相同 Mod ID 的文件（常见于更新 Mod 后未删除旧版本）。".into(),
            suggestions: vec![
                "打开该版本的「内容管理」，找出同名/旧版 Mod 并删除或禁用其中一个".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_mods".into()),
        };
    }

    // 4. Missing mod dependency / incompatible mods
    if lower.contains("modresolutionexception")
        || lower.contains("missing or unsupported mandatory dependencies")
        || lower.contains("incompatible mods found")
        || lower.contains("missingmodexception")
        || (lower.contains("requires mod") && lower.contains("mod"))
    {
        let evidence = collect_evidence(
            &combined,
            &[
                "Incompatible mods found",
                "ModResolutionException",
                "requires",
                "mandatory dependencies",
                "MissingModException",
                "depends on",
            ],
            5,
        );
        return CrashAnalysis {
            category: "missing_dependency".into(),
            title: "缺少前置 Mod 或 Mod 版本不兼容".into(),
            summary: "已安装的某个 Mod 缺少必需的前置库（如 Fabric API、Cloth Config、GeckoLib 等），或与当前 MC/加载器版本不匹配。".into(),
            suggestions: vec![
                "查看下方报错行中提到的缺失 Mod ID，在「内容管理」里搜索并一键安装对应版本".into(),
                "确认所有 Mod 均为当前 MC 版本及加载器专用版本".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_mods".into()),
        };
    }

    // 5. Mixin conflict
    if lower.contains("mixinapplyerror")
        || lower.contains("mixintransformererror")
        || lower.contains("critical injection failure")
        || lower.contains("invalidinjectionexception")
    {
        let evidence = collect_evidence(
            &combined,
            &[
                "MixinApplyError",
                "MixinTransformerError",
                "Critical injection failure",
                "InvalidInjectionException",
                "from mod",
            ],
            5,
        );
        return CrashAnalysis {
            category: "mixin".into(),
            title: "Mod Mixin 注入冲突".into(),
            summary: "两个或多个 Mod 尝试修改同一段游戏底层代码时发生冲突，或某 Mod 与当前 MC/光影/优化 Mod 不兼容。".into(),
            suggestions: vec![
                "根据下方报错行定位冲突的 Mod，在「内容管理」中暂时禁用最近新装的 Mod 逐一排查".into(),
                "将相关 Mod 和 Mod 加载器更新到最新兼容版本".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_mods".into()),
        };
    }

    // 6. GPU / OpenGL / GLFW driver crash
    if lower.contains("glfw error")
        || lower.contains("pixel format not accelerated")
        || lower.contains("wgl:")
        || lower.contains("nvoglv64.dll")
        || lower.contains("atio6axx.dll")
        || lower.contains("ig9icd64.dll")
        || lower.contains("igxeicd64.dll")
    {
        let evidence = collect_evidence(
            &combined,
            &[
                "GLFW error",
                "Pixel format",
                "WGL",
                "nvoglv64.dll",
                "atio6axx.dll",
                "ig9icd64.dll",
                "igxeicd64.dll",
            ],
            4,
        );
        return CrashAnalysis {
            category: "gpu_driver".into(),
            title: "显卡驱动或 OpenGL 渲染异常".into(),
            summary: "游戏在初始化 OpenGL 渲染上下文或调用显卡驱动时崩溃。".into(),
            suggestions: vec![
                "更新 NVIDIA / AMD / Intel 显卡驱动至官网最新正式版".into(),
                "双显卡笔记本建议在「全局设置」开启“优先使用独立显卡”，或在 Windows 图形设置中为 javaw.exe 指定高性能显卡".into(),
            ],
            evidence,
            report_path,
            quick_action: None,
        };
    }

    // 7. JVM native crash (hs_err)
    let is_hs_err_file = report_path
        .as_deref()
        .map(|p| p.to_ascii_lowercase().contains("hs_err_pid"))
        .unwrap_or(false);
    if is_hs_err_file
        || lower.contains("a fatal error has been detected by the java runtime environment")
        || lower.contains("exception_access_violation")
    {
        let evidence = collect_evidence(
            &combined,
            &[
                "A fatal error has been detected",
                "EXCEPTION_ACCESS_VIOLATION",
                "Problematic frame",
            ],
            4,
        );
        return CrashAnalysis {
            category: "jvm_native".into(),
            title: "Java 虚拟机底层崩溃（Native Crash）".into(),
            summary: "JVM 在执行本地代码（如显卡驱动、音频库或原生库）时发生非法内存访问而强制退出。".into(),
            suggestions: vec![
                "尝试更换推荐版本的 64 位 Java（如 Eclipse Temurin）".into(),
                "更新显卡驱动，并排查是否开启了不兼容的额外 JVM 参数或屏幕录制/覆盖层软件".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_settings_java".into()),
        };
    }

    // 8. ClassNotFound / NoSuchMethodError
    if lower.contains("nosuchmethoderror")
        || lower.contains("noclassdeffounderror")
        || lower.contains("classnotfoundexception")
    {
        let evidence = collect_evidence(
            &combined,
            &[
                "NoSuchMethodError",
                "NoClassDefFoundError",
                "ClassNotFoundException",
                "Caused by:",
            ],
            4,
        );
        return CrashAnalysis {
            category: "loader_incompatible".into(),
            title: "类或方法缺失（Mod 与加载器/前置库版本不兼容）".into(),
            summary: "某个 Mod 调用了当前游戏版本或前置库中不存在的类或方法，常见于安装了跨小版本的 Mod。".into(),
            suggestions: vec![
                "核对「内容管理」中的 Mod 是否严格匹配当前 MC 小版本（例如 1.21.1 与 1.21.4 通常不通用）".into(),
                "尝试点击「检查更新」将前置库与 Mod 同步升级".into(),
            ],
            evidence,
            report_path,
            quick_action: Some("open_mods".into()),
        };
    }

    // 9. Corrupt config file
    if lower.contains("jsonsyntaxexception")
        || lower.contains("malformedjsonexception")
        || lower.contains("parsingexception")
    {
        let evidence = collect_evidence(
            &combined,
            &[
                "JsonSyntaxException",
                "MalformedJsonException",
                "ParsingException",
                "config",
            ],
            4,
        );
        return CrashAnalysis {
            category: "config_corrupt".into(),
            title: "游戏或 Mod 配置文件损坏".into(),
            summary: "某个 JSON 或 TOML 配置文件格式损坏，导致游戏启动读取配置时失败。".into(),
            suggestions: vec![
                "根据下方报错定位对应文件名，打开游戏目录的 config 文件夹删除损坏文件后重启自动重新生成".into(),
            ],
            evidence,
            report_path,
            quick_action: None,
        };
    }

    // Fallback
    let evidence = collect_evidence(
        &combined,
        &["Caused by:", "Exception", "Error:", "ERROR", "FATAL"],
        5,
    );
    let code_str = input
        .exit_code
        .map(|c| c.to_string())
        .unwrap_or_else(|| "未知".to_string());
    CrashAnalysis {
        category: "unknown".into(),
        title: format!("游戏异常退出（退出码 {code_str}）"),
        summary: "未命中常见单一故障模式，已为你提取最关键的报错上下文以便进一步排查。".into(),
        suggestions: vec![
            "优先查看下方红色报错行或点击打开完整崩溃报告文件".into(),
            "若是刚刚新增 Mod 后出现，请在「内容管理」中先禁用最近安装的 Mod 测试".into(),
        ],
        evidence,
        report_path,
        quick_action: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};
    use tempfile::tempdir;

    fn make_input(dir: &std::path::Path, lines: &[&str]) -> CrashInput {
        CrashInput {
            game_dir: dir.to_path_buf(),
            started_at: None,
            tail_lines: lines.iter().map(|s| s.to_string()).collect(),
            required_java_major: 21,
            max_memory_mb: 4096,
            exit_code: Some(1),
        }
    }

    #[test]
    fn detects_java_version_mismatch_and_maps_class_file_version() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["java.lang.UnsupportedClassVersionError: net/minecraft/client/main/Main has been compiled by a more recent version of the Java Runtime (class file version 65.0), this version of the Java Runtime only recognizes class file versions up to 61.0"],
        ));
        assert_eq!(res.category, "java_version");
        assert!(res.summary.contains("Java 21"));
        assert_eq!(res.quick_action.as_deref(), Some("open_settings_java"));
    }

    #[test]
    fn detects_out_of_memory_error() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["java.lang.OutOfMemoryError: Java heap space"],
        ));
        assert_eq!(res.category, "oom");
        assert_eq!(res.quick_action.as_deref(), Some("open_settings_memory"));
    }

    #[test]
    fn detects_missing_mod_dependency() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["Incompatible mods found!", "Mod 'Sodium' requires mod 'fabric-api' version 0.100.0 or later"],
        ));
        assert_eq!(res.category, "missing_dependency");
        assert_eq!(res.quick_action.as_deref(), Some("open_mods"));
    }

    #[test]
    fn detects_duplicate_mod() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["net.minecraftforge.fml.loading.EarlyLoadingException: DuplicateModsFoundException: Found duplicate mods: sodium"],
        ));
        assert_eq!(res.category, "duplicate_mod");
        assert_eq!(res.quick_action.as_deref(), Some("open_mods"));
    }

    #[test]
    fn detects_mixin_conflict() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["org.spongepowered.asm.mixin.transformer.throwables.MixinTransformerError: An unexpected critical error was encountered", "Caused by: org.spongepowered.asm.mixin.injection.throwables.InvalidInjectionException: Critical injection failure"],
        ));
        assert_eq!(res.category, "mixin");
        assert_eq!(res.quick_action.as_deref(), Some("open_mods"));
    }

    #[test]
    fn detects_gpu_driver_or_opengl_crash() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["GLFW error 65542: WGL: The driver does not appear to support OpenGL"],
        ));
        assert_eq!(res.category, "gpu_driver");
    }

    #[test]
    fn detects_jvm_native_crash_and_hs_err_file() {
        let dir = tempdir().unwrap();
        let hs = dir.path().join("hs_err_pid1234.log");
        std::fs::write(&hs, "# A fatal error has been detected by the Java Runtime Environment:\n#  EXCEPTION_ACCESS_VIOLATION (0xc0000005)\n").unwrap();
        let res = analyze_crash(&make_input(dir.path(), &["Process exited with code -1073741819"]));
        assert_eq!(res.category, "jvm_native");
        assert_eq!(res.report_path.as_deref(), Some(hs.to_string_lossy().as_ref()));
    }

    #[test]
    fn detects_class_or_method_not_found() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["java.lang.NoSuchMethodError: 'void net.minecraft.class_310.method_1234()'"],
        ));
        assert_eq!(res.category, "loader_incompatible");
    }

    #[test]
    fn detects_corrupt_config_json_or_toml() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["com.google.gson.JsonSyntaxException: com.google.gson.stream.MalformedJsonException: Use JsonReader.setLenient"],
        ));
        assert_eq!(res.category, "config_corrupt");
    }

    #[test]
    fn ignores_crash_report_older_than_launch_start_time() {
        let dir = tempdir().unwrap();
        let cr_dir = dir.path().join("crash-reports");
        std::fs::create_dir_all(&cr_dir).unwrap();
        let old_report = cr_dir.join("crash-old.txt");
        std::fs::write(&old_report, "java.lang.OutOfMemoryError: Java heap space\n").unwrap();
        // Pretend launch started 10 minutes in the future so old_report is stale
        let future_start = SystemTime::now() + Duration::from_secs(600);
        let res = analyze_crash(&CrashInput {
            game_dir: dir.path().to_path_buf(),
            started_at: Some(future_start),
            tail_lines: vec!["java.lang.IllegalStateException: fresh crash".into()],
            required_java_major: 21,
            max_memory_mb: 4096,
            exit_code: Some(1),
        });
        assert_eq!(res.category, "unknown");
        assert_eq!(res.report_path, None);
    }

    #[test]
    fn falls_back_to_unknown_with_caused_by_evidence() {
        let dir = tempdir().unwrap();
        let res = analyze_crash(&make_input(
            dir.path(),
            &["[main/INFO] Starting...", "Caused by: java.lang.RuntimeException: Weird custom failure"],
        ));
        assert_eq!(res.category, "unknown");
        assert!(res.evidence.iter().any(|l| l.contains("Weird custom failure")));
    }

    #[test]
    fn reads_head_of_long_crash_report_over_400_lines() {
        let dir = tempdir().unwrap();
        let cr_dir = dir.path().join("crash-reports");
        std::fs::create_dir_all(&cr_dir).unwrap();
        let mut content = String::from(
            "---- Minecraft Crash Report ----\njava.lang.OutOfMemoryError: Java heap space\n\tat net.minecraft.Main.main(Main.java:10)\n-- System Details --\n",
        );
        for i in 0..550 {
            content.push_str(&format!("\tmod_{i}: Example Mod {i} 1.0.0\n"));
        }
        std::fs::write(cr_dir.join("crash-long.txt"), content).unwrap();

        let res = analyze_crash(&CrashInput {
            game_dir: dir.path().to_path_buf(),
            started_at: None,
            tail_lines: vec![],
            required_java_major: 21,
            max_memory_mb: 4096,
            exit_code: Some(1),
        });
        assert_eq!(res.category, "oom");
    }
}
