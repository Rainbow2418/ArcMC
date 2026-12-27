use crate::content::{LocalContentItem, RemoteContentHit, RemoteContentSource, ZhDictStatus};
use crate::error::LauncherError;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const CACHE_TTL_SECS: i64 = 7 * 24 * 3600;
const MIN_VALID_REMOTE_ENTRIES: usize = 100;

/// Public community-maintained Chinese Minecraft mod dictionary mirrors (HMCL `mod.csv` format).
const REMOTE_DICT_URLS: &[&str] = &[
    "https://cdn.jsdelivr.net/gh/HMCL-dev/HMCL@main/HMCL/src/main/resources/assets/addon/mod.csv",
    "https://fastly.jsdelivr.net/gh/HMCL-dev/HMCL@main/HMCL/src/main/resources/assets/addon/mod.csv",
    "https://raw.githubusercontent.com/HMCL-dev/HMCL/main/HMCL/src/main/resources/assets/addon/mod.csv",
];

#[derive(Debug, Clone)]
pub struct ModDictEntry {
    pub curseforge_slug: String,
    pub modrinth_slug: String,
    pub zh_name: String,
    pub en_name: String,
    pub abbr: String,
    pub mod_ids: Vec<String>,
    // Pre-lowercased fields for fast matching
    zh_lower: String,
    en_lower: String,
    abbr_lower: String,
}

#[derive(Debug, Clone, Default)]
pub struct ChineseQueryPlan {
    /// Top matched slugs to fetch directly (Modrinth `/projects?ids=...`) or pin to top.
    pub direct_slugs: Vec<String>,
    /// 1-2 English keywords to run standard search (broadens results + covers add-ons/pagination).
    pub fallback_queries: Vec<String>,
}

/// Returns true if the input contains any CJK Unified Ideograph character.
pub fn contains_cjk(input: &str) -> bool {
    input.chars().any(|c| {
        ('\u{4E00}'..='\u{9FFF}').contains(&c)
            || ('\u{3400}'..='\u{4DBF}').contains(&c)
            || ('\u{F900}'..='\u{FAFF}').contains(&c)
    })
}

fn normalize_en_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn normalize_slug(s: &str) -> String {
    s.trim().to_ascii_lowercase()
}

/// Strip parenthetical subtitles from English names when turning them into search queries,
/// e.g. `"Just Enough Items (JEI)"` -> `"Just Enough Items"`.
fn clean_en_for_query(en: &str) -> String {
    let mut out = String::with_capacity(en.len());
    let mut depth = 0usize;
    for ch in en.chars() {
        match ch {
            '(' | '[' | '（' => depth += 1,
            ')' | ']' | '）' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        en.trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Parse a single RFC-4180 CSV line into fields (supports double-quoted fields and `""` escapes).
pub fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::with_capacity(8);
    let mut current = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(c);
            }
        } else if c == '"' && current.is_empty() {
            in_quotes = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    fields.push(current);
    fields
}

/// Curated built-in Chinese dictionary covering top mods, shaders, and resource packs.
/// Always merged as a fallback/supplement (especially for shaders & resource packs not in mod.csv).
const BUILTIN_ENTRIES: &[(&str, &str, &str, &str, &str, &str)] = &[
    // (curseforge_slug, modrinth_slug, zh_name, en_name, abbr, mod_ids)
    // Core optimization & APIs
    ("sodium", "sodium", "钠", "Sodium", "Sodium", "sodium"),
    ("lithium", "lithium", "锂", "Lithium", "Lithium", "lithium"),
    ("phosphor", "phosphor", "磷", "Phosphor", "Phosphor", "phosphor"),
    ("irisshaders", "iris", "鸢尾光影", "Iris Shaders", "Iris", "iris"),
    ("oculus", "oculus", "眼眸光影", "Oculus", "Oculus", "oculus"),
    ("embeddium", "embeddium", "铷/嵌入钠", "Embeddium", "Embeddium", "embeddium"),
    ("rubidium", "rubidium", "铷", "Rubidium", "Rubidium", "rubidium"),
    ("sodium-extra", "sodium-extra", "钠·扩展", "Sodium Extra", "", "sodium-extra"),
    ("reeses-sodium-options", "reeses-sodium-options", "里斯的钠视频界面", "Reese's Sodium Options", "", "reeses-sodium-options"),
    ("indium", "indium", "铟", "Indium", "", "indium"),
    ("ferritecore", "ferrite-core", "铁氧体磁芯", "FerriteCore", "", "ferritecore"),
    ("entityculling", "entityculling", "实体渲染机制优化", "Entity Culling", "", "entityculling"),
    ("immediatelyfast", "immediatelyfast", "极速渲染", "ImmediatelyFast", "", "immediatelyfast"),
    ("modernfix", "modernfix", "现代修复", "ModernFix", "", "modernfix"),
    ("krypton", "krypton", "氪", "Krypton", "", "krypton"),
    ("starlight", "starlight", "星光", "Starlight", "", "starlight"),
    ("memoryleakfix", "memoryleakfix", "内存泄漏修复", "Memory Leak Fix", "", "memoryleakfix"),
    ("spark", "spark", "火花性能分析", "spark", "spark", "spark"),
    ("clumps", "clumps", "经验机制改革", "Clumps", "", "clumps"),
    ("ai-improvements", "ai-improvements", "AI优化", "AI Improvements", "", "aiimprovements"),
    ("fabric-api", "fabric-api", "Fabric 前置 API", "Fabric API", "FAPI", "fabric-api;fabric"),
    ("modmenu", "modmenu", "模组菜单", "Mod Menu", "", "modmenu"),
    ("cloth-config", "cloth-config", "Cloth Config 配置库", "Cloth Config API", "", "cloth-config;cloth-config2"),
    ("architectury-api", "architectury-api", "架构 API", "Architectury API", "", "architectury"),
    ("geckolib", "geckolib", "壁虎动画库", "GeckoLib", "", "geckolib;geckolib3"),
    ("curios", "curios", "饰品栏", "Curios API", "", "curios"),
    ("trinkets", "trinkets", "饰品栏 (Fabric)", "Trinkets", "", "trinkets"),
    ("patchouli", "patchouli", "帕秋莉手册", "Patchouli", "", "patchouli"),
    ("kotlin-for-forge", "kotlin-for-forge", "Forge Kotlin 前置", "Kotlin for Forge", "", "kotlinforforge"),
    ("fabric-language-kotlin", "fabric-language-kotlin", "Fabric Kotlin 前置", "Fabric Language Kotlin", "", "fabric-language-kotlin"),
    // Recipes / UI / HUD / Maps
    ("jei", "jei", "JEI 物品管理器", "Just Enough Items", "JEI", "jei"),
    ("roughly-enough-items", "rei", "REI 物品管理器", "Roughly Enough Items", "REI", "roughlyenoughitems"),
    ("emi", "emi", "EMI 物品与合成表", "EMI", "EMI", "emi"),
    ("jade", "jade", "玉 🔍 (信息显示)", "Jade", "Jade", "jade"),
    ("wthit", "wthit", "这是什么 (WTHIT)", "WTHIT", "WTHIT", "wthit"),
    ("appleskin", "appleskin", "苹果皮", "AppleSkin", "", "appleskin"),
    ("xaeros-minimap", "xaeros-minimap", "Xaero的小地图", "Xaero's Minimap", "", "xaerominimap"),
    ("xaeros-world-map", "xaeros-world-map", "Xaero的世界地图", "Xaero's World Map", "", "xaeroworldmap"),
    ("journeymap", "journeymap", "旅行地图", "JourneyMap", "JM", "journeymap"),
    ("mouse-tweaks", "mouse-tweaks", "鼠标手势", "Mouse Tweaks", "", "mousetweaks"),
    ("inventory-profiles-next", "inventory-profiles-next", "一键背包整理 Next", "Inventory Profiles Next", "IPN", "inventoryprofilesnext"),
    ("betterf3", "betterf3", "更好的 F3 调试界面", "BetterF3", "", "betterf3"),
    ("controlling", "controlling", "键位冲突显示", "Controlling", "", "controlling"),
    ("chat-heads", "chat-heads", "聊天头像", "Chat Heads", "", "chat_heads"),
    ("no-chat-reports", "no-chat-reports", "禁用聊天举报", "No Chat Reports", "", "nochatreports"),
    // Gameplay / Tech / Magic / Farming / Adventure
    ("create", "create", "机械动力", "Create", "Create", "create"),
    ("create-fabric", "create-fabric", "机械动力 (Fabric)", "Create Fabric", "", "create"),
    ("farmers-delight", "farmers-delight", "农夫乐事", "Farmer's Delight", "FD", "farmersdelight"),
    ("farmers-delight-refabricated", "farmers-delight-refabricated", "农夫乐事 (Fabric)", "Farmer's Delight Refabricated", "", "farmersdelight"),
    ("the-twilight-forest", "the-twilight-forest", "暮色森林", "The Twilight Forest", "TF", "twilightforest"),
    ("aether", "aether", "天境 / 以太", "The Aether", "", "aether"),
    ("touhou-little-maid", "touhou-little-maid", "车万女仆", "Touhou Little Maid", "TLM", "touhou_little_maid"),
    ("botania", "botania", "植物魔法", "Botania", "", "botania"),
    ("mekanism", "mekanism", "通用机械", "Mekanism", "Mek", "mekanism"),
    ("applied-energistics-2", "ae2", "应用能源2", "Applied Energistics 2", "AE2", "ae2;appliedenergistics2"),
    ("refined-storage", "refined-storage", "精致存储", "Refined Storage", "RS", "refinedstorage"),
    ("sophisticated-backpacks", "sophisticated-backpacks", "精妙背包", "Sophisticated Backpacks", "", "sophisticatedbackpacks"),
    ("sophisticated-storage", "sophisticated-storage", "精妙存储", "Sophisticated Storage", "", "sophisticatedstorage"),
    ("travelers-backpack", "travelers-backpack", "旅行者背包", "Traveler's Backpack", "", "travelersbackpack"),
    ("iron-chests", "iron-chests", "更多箱子", "Iron Chests", "", "ironchest"),
    ("waystones", "waystones", "传送石碑", "Waystones", "", "waystones"),
    ("carry-on", "carry-on", "搬箱子", "Carry On", "", "carryon"),
    ("biomes-o-plenty", "biomes-o-plenty", "超多生物群系", "Biomes O' Plenty", "BOP", "biomesoplenty"),
    ("terralith", "terralith", "Terralith 地形大修", "Terralith", "", "terralith"),
    ("alexs-mobs", "alexs-mobs", "Alex的生物", "Alex's Mobs", "", "alexsmobs"),
    ("ice-and-fire-dragons", "ice-and-fire-dragons", "冰火传说", "Ice and Fire: Dragons", "IaF", "iceandfire"),
    ("l_ender-s-cataclysm", "l_enders-cataclysm", "灾变", "L_Ender's Cataclysm", "", "cataclysm"),
    ("slashblade-resharped", "slashblade-resharped", "拔刀剑：重锋", "SlashBlade Resharped", "", "slashblade"),
    ("tinkers-construct", "tinkers-construct", "匠魂", "Tinkers' Construct", "TiC", "tconstruct"),
    ("thermal-expansion", "thermal-expansion", "热力膨胀", "Thermal Expansion", "TE", "thermal_expansion"),
    ("immersive-engineering", "immersive-engineering", "沉浸工程", "Immersive Engineering", "IE", "immersiveengineering"),
    ("blood-magic", "blood-magic", "血魔法", "Blood Magic", "", "bloodmagic"),
    ("ars-nouveau", "ars-nouveau", "新生魔艺", "Ars Nouveau", "", "ars_nouveau"),
    ("irons-spells-n-spellbooks", "irons-spells-n-spellbooks", "Iron的法术与魔法书", "Iron's Spells 'n Spellbooks", "", "irons_spellbooks"),
    ("cobblemon", "cobblemon", "方块的宝可梦", "Cobblemon", "", "cobblemon"),
    ("quark", "quark", "夸克", "Quark", "", "quark"),
    ("supplementaries", "supplementaries", "锦致装饰", "Supplementaries", "", "supplementaries"),
    ("mrcrayfish-furniture-mod-refurbished", "refurbished-furniture", "MrCrayfish的家具：重制", "MrCrayfish's Furniture Mod: Refurbished", "", "refurbished_furniture"),
    ("macaws-furniture", "macaws-furniture", "Macaw的家具", "Macaw's Furniture", "", "mcwfurnitures"),
    ("chipped", "chipped", "凿子与装饰方块", "Chipped", "", "chipped"),
    ("timeless-and-classics-zero", "timeless-and-classics-zero", "永恒枪械工坊：零", "Timeless and Classics Zero", "TaCZ", "tacz"),
    ("better-combat-by-daedelus", "better-combat", "更好的战斗", "Better Combat", "", "bettercombat"),
    ("epic-fight-mod", "epic-fight", "史诗战斗", "Epic Fight", "", "epicfight"),
    ("security-craft", "security-craft", "安全工艺", "SecurityCraft", "", "securitycraft"),
    ("corpse", "corpse", "尸体 (死亡保留)", "Corpse", "", "corpse"),
    ("gravestone-mod", "gravestone-mod", "墓碑", "Gravestone Mod", "", "gravestone"),
    ("ftb-ultimine-forge", "ftb-ultimine", "FTB 连锁挖矿", "FTB Ultimine", "", "ftbultimine"),
    ("falling-tree", "fallingtree", "砍树", "FallingTree", "", "fallingtree"),
    ("vein-mining", "vein-mining", "矿脉连锁挖矿", "Vein Mining", "", "veinmining"),
    // Visual / Audio / Building / Utility / Multiplayer
    ("simple-voice-chat", "simple-voice-chat", "简单语音聊天", "Simple Voice Chat", "SVC", "voicechat"),
    ("distant-horizons", "distant-horizons", "遥远的地平线 (LOD视距)", "Distant Horizons", "DH", "distanthorizons"),
    ("litematica", "litematica", "投影", "Litematica", "", "litematica"),
    ("tweakeroo", "tweakeroo", "Tweakeroo 辅助微调", "Tweakeroo", "", "tweakeroo"),
    ("minihud", "minihud", "MiniHUD 迷你信息显示", "MiniHUD", "", "minihud"),
    ("freecam", "freecam", "灵魂出窍 / 自由视角", "Freecam", "", "freecam"),
    ("zoomify", "zoomify", "望远镜放大", "Zoomify", "", "zoomify"),
    ("wi-zoom", "wi-zoom", "平滑缩放", "WI Zoom", "", "wi_zoom"),
    ("continuity", "continuity", "连接材质 (Continuity)", "Continuity", "", "continuity"),
    ("lambdynamiclights", "lambdynamiclights", "动态光源", "LambDynamicLights", "", "lambdynlights"),
    ("sound-physics-remastered", "sound-physics-remastered", "物理声效重制", "Sound Physics Remastered", "", "sound_physics_remastered"),
    ("presence-footsteps", "presence-footsteps", "真实脚步声", "Presence Footsteps", "", "presencefootsteps"),
    ("physics-mod", "physics-mod", "真实物理模组", "Physics Mod", "", "physicsmod"),
    ("first-person-model", "first-person-model", "真实第一人称模型", "First-person Model", "", "firstperson"),
    ("skin-layers-3d", "3dskinlayers", "3D 皮肤层", "3D Skin Layers", "", "skinlayers3d"),
    ("not-enough-animations", "not-enough-animations", "更多玩家动画", "Not Enough Animations", "", "notenoughanimations"),
    ("eating-animation-fabric", "eating-animation", "进食动画", "Eating Animation", "", "eatinganimationid"),
    ("worldedit", "worldedit", "创世神", "WorldEdit", "WE", "worldedit"),
    ("axiom", "axiom", "公理建筑编辑器", "Axiom", "", "axiom"),
    ("e4mc", "e4mc", "e4mc 局域网联机", "e4mc", "", "e4mc_minecraft"),
    ("essential-mod", "essential", "Essential 联机工具", "ESSENTIAL Mod", "", "essential"),
    ("i18nupdatemod", "i18nupdatemod", "自动汉化更新", "I18nUpdateMod", "I18n", "i18nupdatemod"),
    // Popular Shaders
    ("complementary-reimagined", "complementary-reimagined", "互补光影·重制版", "Complementary Shaders - Reimagined", "", ""),
    ("complementary-unbound", "complementary-unbound", "互补光影·无界版", "Complementary Shaders - Unbound", "", ""),
    ("bsl-shaders", "bsl-shaders", "BSL 光影", "BSL Shaders", "BSL", ""),
    ("solas-shader", "solas-shader", "Solas 唯美光影", "Solas Shader", "", ""),
    ("makeup-ultra-fast-shader", "makeup-ultra-fast-shaders", "MakeUp 超流畅低配光影", "MakeUp - Ultra Fast", "", ""),
    ("rethinking-voxels", "rethinking-voxels", "体素追踪光影", "Rethinking Voxels", "", ""),
    ("sildurs-vibrant-shaders", "sildurs-vibrant-shaders", "Sildur's 绚丽光影", "Sildur's Vibrant Shaders", "", ""),
    ("bliss-shader", "bliss-shader", "Bliss 自然氛围光影", "Bliss Shaders", "", ""),
    ("photon-shader", "photon-shader", "Photon 光子光影", "Photon Shader", "", ""),
    ("miniature-shader", "miniature-shader", "微缩轻量光影", "Miniature Shader", "", ""),
    // Popular Resource Packs
    ("fresh-animations", "fresh-animations", "生物清新动画", "Fresh Animations", "", ""),
    ("faithful-32x", "faithful-32x", "Faithful 32x 高清原版材质", "Faithful 32x", "", ""),
    ("bare-bones", "bare-bones", "宣传片风格简化材质", "Bare Bones", "", ""),
    ("stay-true", "stay-true", "保持本色美化材质", "Stay True", "", ""),
    ("3d-crops-revamped", "3d-crops-revamped", "3D 作物模型", "3D Crops Revamped", "", ""),
    ("visual-enchantments", "visual-enchantments", "附魔物品可视化", "Visual Enchantments", "", ""),
    ("xalis-enhanced-vanilla", "xalis-enhanced-vanilla", "Xali 原版增强材质", "xali's Enhanced Vanilla", "", ""),
];

/// Common Chinese gameplay / category keywords mapped to effective English search terms.
const TOPIC_KEYWORDS: &[(&str, &str)] = &[
    ("小地图", "minimap"),
    ("世界地图", "world map"),
    ("地图", "map"),
    ("连锁挖矿", "ultimine"),
    ("连锁", "veinminer"),
    ("一键砍树", "fallingtree"),
    ("砍树", "tree"),
    ("背包整理", "inventory"),
    ("一键整理", "inventory"),
    ("背包", "backpack"),
    ("箱子", "chest"),
    ("存储", "storage"),
    ("合成表", "recipe"),
    ("物品管理器", "jei"),
    ("光影", "shader"),
    ("动态光源", "dynamic lights"),
    ("优化", "optimization"),
    ("帧数", "performance"),
    ("帧率", "fps"),
    ("性能", "performance"),
    ("家具", "furniture"),
    ("装饰", "decoration"),
    ("食物", "food"),
    ("美食", "food"),
    ("料理", "cooking"),
    ("农业", "farming"),
    ("种田", "farming"),
    ("作物", "crops"),
    ("魔法", "magic"),
    ("法术", "spell"),
    ("科技", "tech"),
    ("工业", "industrial"),
    ("机械", "create"),
    ("枪械", "gun"),
    ("武器", "weapon"),
    ("剑", "sword"),
    ("战斗", "combat"),
    ("怪物", "mobs"),
    ("生物", "mobs"),
    ("恐龙", "dinosaur"),
    ("龙", "dragon"),
    ("地牢", "dungeon"),
    ("遗迹", "structures"),
    ("建筑", "building"),
    ("投影", "litematica"),
    ("地形", "terrain"),
    ("群系", "biomes"),
    ("维度", "dimension"),
    ("声音", "sound"),
    ("音效", "sound"),
    ("脚步声", "footsteps"),
    ("动画", "animation"),
    ("血条", "health bar"),
    ("血量", "health"),
    ("信息显示", "jade"),
    ("墓碑", "gravestone"),
    ("尸体", "corpse"),
    ("死亡", "grave"),
    ("传送", "waystones"),
    ("联机", "multiplayer"),
    ("语音", "voice chat"),
    ("汉化", "i18n"),
    ("翻译", "translation"),
    ("材质", "texture"),
    ("高清", "faithful"),
    ("皮肤", "skin"),
    ("饰品", "curios"),
    ("坐骑", "mount"),
    ("宠物", "pet"),
    ("宝可梦", "cobblemon"),
    ("神奇宝贝", "pokemon"),
    ("物理", "physics"),
    ("天气", "weather"),
    ("季节", "seasons"),
    ("僵尸", "zombie"),
    ("村民", "villager"),
    ("附魔", "enchantment"),
    ("刷怪笼", "spawner"),
    ("望远镜", "zoom"),
    ("缩放", "zoom"),
    ("灵魂出窍", "freecam"),
    ("第一人称", "first person"),
    ("女仆", "maid"),
    ("拔刀剑", "slashblade"),
    ("匠魂", "tinkers"),
    ("暮色", "twilight"),
    ("天境", "aether"),
    ("灾变", "cataclysm"),
];

pub struct ZhModDict {
    entries: Vec<ModDictEntry>,
    by_modrinth_slug: HashMap<String, usize>,
    by_curseforge_slug: HashMap<String, usize>,
    by_mod_id: HashMap<String, usize>,
    by_en_name: HashMap<String, usize>,
    pub source: String,
    pub updated_at: Option<i64>,
}

impl ZhModDict {
    pub fn builtin() -> Self {
        let mut builder = DictBuilder::new("builtin", None);
        builder.extend_builtin();
        builder.build()
    }

    pub fn from_csv_with_builtin(csv_text: &str, source: &str, updated_at: Option<i64>) -> Self {
        let mut builder = DictBuilder::new(source, updated_at);
        builder.extend_csv(csv_text);
        builder.extend_builtin();
        builder.build()
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    fn zh_if_useful(entry: &ModDictEntry) -> Option<String> {
        let zh = entry.zh_name.trim();
        if zh.is_empty() {
            return None;
        }
        Some(zh.to_string())
    }

    /// Look up the Chinese display name for a remote hit.
    pub fn lookup_remote_zh(
        &self,
        source: RemoteContentSource,
        slug: &str,
        title: &str,
    ) -> Option<String> {
        let slug_norm = normalize_slug(slug);
        if !slug_norm.is_empty() {
            let primary = match source {
                RemoteContentSource::Modrinth => self
                    .by_modrinth_slug
                    .get(&slug_norm)
                    .or_else(|| self.by_curseforge_slug.get(&slug_norm)),
                RemoteContentSource::Curseforge => self
                    .by_curseforge_slug
                    .get(&slug_norm)
                    .or_else(|| self.by_modrinth_slug.get(&slug_norm)),
            };
            if let Some(&idx) = primary.or_else(|| self.by_mod_id.get(&slug_norm)) {
                if let Some(zh) = Self::zh_if_useful(&self.entries[idx]) {
                    return Some(zh);
                }
            }
        }
        let en_key = normalize_en_key(title);
        if !en_key.is_empty() {
            if let Some(&idx) = self.by_en_name.get(&en_key) {
                if let Some(zh) = Self::zh_if_useful(&self.entries[idx]) {
                    return Some(zh);
                }
            }
        }
        None
    }

    /// Look up the Chinese display name for a locally installed mod/shader/resourcepack.
    pub fn lookup_local_zh(&self, mod_id: Option<&str>, display_name: &str) -> Option<String> {
        if let Some(id) = mod_id {
            let norm = normalize_slug(id);
            let dash = norm.replace('_', "-");
            if let Some(&idx) = self
                .by_mod_id
                .get(&norm)
                .or_else(|| self.by_mod_id.get(&dash))
                .or_else(|| self.by_modrinth_slug.get(&norm))
                .or_else(|| self.by_modrinth_slug.get(&dash))
                .or_else(|| self.by_curseforge_slug.get(&norm))
                .or_else(|| self.by_curseforge_slug.get(&dash))
            {
                if let Some(zh) = Self::zh_if_useful(&self.entries[idx]) {
                    return Some(zh);
                }
            }
        }
        let en_key = normalize_en_key(display_name);
        if !en_key.is_empty() {
            if let Some(&idx) = self.by_en_name.get(&en_key) {
                if let Some(zh) = Self::zh_if_useful(&self.entries[idx]) {
                    return Some(zh);
                }
            }
        }
        None
    }

    pub fn annotate_remote_hits(&self, hits: &mut [RemoteContentHit]) {
        for hit in hits {
            if let Some(zh) = self.lookup_remote_zh(hit.source, &hit.slug, &hit.title) {
                if !zh.eq_ignore_ascii_case(hit.title.trim()) {
                    hit.zh_title = Some(zh);
                }
            }
        }
    }

    pub fn annotate_local_items(&self, items: &mut [LocalContentItem]) {
        for item in items {
            if let Some(zh) = self.lookup_local_zh(item.mod_id.as_deref(), &item.display_name) {
                if !zh.eq_ignore_ascii_case(item.display_name.trim()) {
                    item.zh_title = Some(zh);
                }
            }
        }
    }

    /// Translate a Chinese (or mixed Chinese+English) query into concrete platform slugs
    /// and 1-2 English fallback search terms.
    pub fn plan_chinese_query(&self, query: &str, source: RemoteContentSource) -> ChineseQueryPlan {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return ChineseQueryPlan::default();
        }
        let tokens: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();

        // Score dictionary entries
        let mut scored: Vec<(i32, usize)> = Vec::new();
        for (idx, e) in self.entries.iter().enumerate() {
            let mut score = 0i32;

            if e.zh_lower == q || (!e.abbr_lower.is_empty() && e.abbr_lower == q) {
                score = 130;
            } else if !e.zh_lower.is_empty() && e.zh_lower.starts_with(&q) {
                score = 100;
            } else if !e.zh_lower.is_empty() && e.zh_lower.contains(&q) {
                score = 80;
            } else if tokens.len() > 1 {
                let all_hit = tokens.iter().all(|tok| {
                    e.zh_lower.contains(tok)
                        || e.en_lower.contains(tok)
                        || (!e.abbr_lower.is_empty() && e.abbr_lower.contains(tok))
                });
                if all_hit {
                    score = 70;
                }
            }

            if score == 0 {
                continue;
            }

            // Prefer entries that actually have a slug for the target platform
            let has_preferred = match source {
                RemoteContentSource::Modrinth => !e.modrinth_slug.is_empty(),
                RemoteContentSource::Curseforge => !e.curseforge_slug.is_empty(),
            };
            let has_any_slug = !e.modrinth_slug.is_empty() || !e.curseforge_slug.is_empty();
            if has_preferred {
                score += 15;
            } else if has_any_slug {
                score += 6;
            }

            // Shorter Chinese title = closer exact match
            let len_penalty = (e.zh_name.chars().count().min(30) as i32) / 3;
            score -= len_penalty;

            scored.push((score, idx));
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut direct_slugs = Vec::new();
        let mut seen_slugs = HashSet::new();
        let mut fallback_queries = Vec::new();
        let mut seen_fallbacks = HashSet::new();

        for &(_, idx) in scored.iter().take(24) {
            let e = &self.entries[idx];
            let preferred_slug = match source {
                RemoteContentSource::Modrinth => {
                    if !e.modrinth_slug.is_empty() {
                        &e.modrinth_slug
                    } else {
                        &e.curseforge_slug
                    }
                }
                RemoteContentSource::Curseforge => {
                    if !e.curseforge_slug.is_empty() {
                        &e.curseforge_slug
                    } else {
                        &e.modrinth_slug
                    }
                }
            };
            if !preferred_slug.is_empty()
                && direct_slugs.len() < 15
                && seen_slugs.insert(preferred_slug.clone())
            {
                direct_slugs.push(preferred_slug.clone());
            }
        }

        // Check topic keyword table (exact match first, then substring match)
        let mut exact_topic: Option<&str> = None;
        let mut partial_topics: Vec<&str> = Vec::new();
        for &(zh_kw, en_kw) in TOPIC_KEYWORDS {
            if q == zh_kw {
                exact_topic = Some(en_kw);
                break;
            } else if q.contains(zh_kw) {
                partial_topics.push(en_kw);
            }
        }

        if let Some(en_kw) = exact_topic {
            let lower = en_kw.to_ascii_lowercase();
            if seen_fallbacks.insert(lower) {
                fallback_queries.push(en_kw.to_string());
            }
        }

        // Add top dictionary entry's clean English name as a fallback query (great for finding add-ons, e.g. Create -> Create: Steam 'n' Rails)
        for &(_, idx) in scored.iter().take(4) {
            if fallback_queries.len() >= 2 {
                break;
            }
            let e = &self.entries[idx];
            let candidate = if !e.en_name.trim().is_empty() {
                clean_en_for_query(&e.en_name)
            } else if !e.modrinth_slug.is_empty() {
                e.modrinth_slug.replace('-', " ")
            } else if !e.curseforge_slug.is_empty() {
                e.curseforge_slug.replace('-', " ")
            } else {
                continue;
            };
            let trimmed = candidate.trim();
            if trimmed.is_empty() || contains_cjk(trimmed) {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if seen_fallbacks.insert(lower) {
                fallback_queries.push(trimmed.to_string());
            }
        }

        // If still fewer than 2 fallback queries, add partial topic matches
        for en_kw in partial_topics {
            if fallback_queries.len() >= 2 {
                break;
            }
            let lower = en_kw.to_ascii_lowercase();
            if seen_fallbacks.insert(lower) {
                fallback_queries.push(en_kw.to_string());
            }
        }

        // Also preserve any Latin words the user typed in a mixed query (e.g. "机械动力 train")
        if fallback_queries.is_empty() {
            let latin_parts: Vec<&str> = tokens
                .iter()
                .copied()
                .filter(|t| !contains_cjk(t))
                .collect();
            if !latin_parts.is_empty() {
                fallback_queries.push(latin_parts.join(" "));
            }
        }

        ChineseQueryPlan {
            direct_slugs,
            fallback_queries,
        }
    }
}

struct DictBuilder {
    entries: Vec<ModDictEntry>,
    by_modrinth_slug: HashMap<String, usize>,
    by_curseforge_slug: HashMap<String, usize>,
    by_mod_id: HashMap<String, usize>,
    by_en_name: HashMap<String, usize>,
    source: String,
    updated_at: Option<i64>,
}

impl DictBuilder {
    fn new(source: &str, updated_at: Option<i64>) -> Self {
        Self {
            entries: Vec::new(),
            by_modrinth_slug: HashMap::new(),
            by_curseforge_slug: HashMap::new(),
            by_mod_id: HashMap::new(),
            by_en_name: HashMap::new(),
            source: source.to_string(),
            updated_at,
        }
    }

    fn push_entry(&mut self, entry: ModDictEntry, skip_if_slug_exists: bool) {
        if skip_if_slug_exists {
            let mr_exists = !entry.modrinth_slug.is_empty()
                && self.by_modrinth_slug.contains_key(&entry.modrinth_slug);
            let cf_exists = !entry.curseforge_slug.is_empty()
                && self.by_curseforge_slug.contains_key(&entry.curseforge_slug);
            if mr_exists || cf_exists {
                return;
            }
        }

        let idx = self.entries.len();
        if !entry.modrinth_slug.is_empty() {
            self.by_modrinth_slug
                .entry(entry.modrinth_slug.clone())
                .or_insert(idx);
        }
        if !entry.curseforge_slug.is_empty() {
            self.by_curseforge_slug
                .entry(entry.curseforge_slug.clone())
                .or_insert(idx);
        }
        for mid in &entry.mod_ids {
            if !mid.is_empty() {
                self.by_mod_id.entry(mid.clone()).or_insert(idx);
            }
        }
        let en_key = normalize_en_key(&entry.en_name);
        if !en_key.is_empty() {
            self.by_en_name.entry(en_key).or_insert(idx);
        }
        self.entries.push(entry);
    }

    fn extend_csv(&mut self, csv_text: &str) {
        for raw_line in csv_text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields = parse_csv_line(line);
            if fields.len() < 5 {
                continue;
            }
            let cf_slug = normalize_slug(&fields[1]);
            let mr_slug = normalize_slug(&fields[2]);
            let zh_name = fields[3].trim().to_string();
            let en_name = fields[4].trim().to_string();
            let abbr = fields.get(5).map(|s| s.trim().to_string()).unwrap_or_default();
            let mod_ids: Vec<String> = fields
                .get(6)
                .map(|s| {
                    s.split(';')
                        .map(normalize_slug)
                        .filter(|id| !id.is_empty())
                        .collect()
                })
                .unwrap_or_default();

            if zh_name.is_empty() {
                continue;
            }
            let zh_lower = zh_name.to_lowercase();
            let en_lower = en_name.to_lowercase();
            let abbr_lower = abbr.to_lowercase();

            self.push_entry(
                ModDictEntry {
                    curseforge_slug: cf_slug,
                    modrinth_slug: mr_slug,
                    zh_name,
                    en_name,
                    abbr,
                    mod_ids,
                    zh_lower,
                    en_lower,
                    abbr_lower,
                },
                false,
            );
        }
    }

    fn extend_builtin(&mut self) {
        let skip_existing = !self.entries.is_empty();
        for &(cf, mr, zh, en, abbr, mids) in BUILTIN_ENTRIES {
            let cf_slug = normalize_slug(cf);
            let mr_slug = normalize_slug(mr);
            let zh_name = zh.to_string();
            let en_name = en.to_string();
            let abbr_s = abbr.to_string();
            let mod_ids: Vec<String> = mids
                .split(';')
                .map(normalize_slug)
                .filter(|id| !id.is_empty())
                .collect();
            let zh_lower = zh_name.to_lowercase();
            let en_lower = en_name.to_lowercase();
            let abbr_lower = abbr_s.to_lowercase();

            self.push_entry(
                ModDictEntry {
                    curseforge_slug: cf_slug,
                    modrinth_slug: mr_slug,
                    zh_name,
                    en_name,
                    abbr: abbr_s,
                    mod_ids,
                    zh_lower,
                    en_lower,
                    abbr_lower,
                },
                skip_existing,
            );
        }
    }

    fn build(self) -> ZhModDict {
        ZhModDict {
            entries: self.entries,
            by_modrinth_slug: self.by_modrinth_slug,
            by_curseforge_slug: self.by_curseforge_slug,
            by_mod_id: self.by_mod_id,
            by_en_name: self.by_en_name,
            source: self.source,
            updated_at: self.updated_at,
        }
    }
}

struct SyncingGuard<'a>(&'a AtomicBool);
impl Drop for SyncingGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn file_mtime_epoch(path: &Path) -> Option<i64> {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
}

fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub struct ZhDictManager {
    cache_path: PathBuf,
    dict: RwLock<Arc<ZhModDict>>,
    syncing: AtomicBool,
}

impl ZhDictManager {
    pub fn load_initial(cache_path: PathBuf) -> Self {
        let initial = if cache_path.is_file() {
            match std::fs::read_to_string(&cache_path) {
                Ok(text) => {
                    let mtime = file_mtime_epoch(&cache_path);
                    let loaded = ZhModDict::from_csv_with_builtin(&text, "community", mtime);
                    if loaded.entry_count() >= BUILTIN_ENTRIES.len() + MIN_VALID_REMOTE_ENTRIES {
                        loaded
                    } else {
                        ZhModDict::builtin()
                    }
                }
                Err(_) => ZhModDict::builtin(),
            }
        } else {
            ZhModDict::builtin()
        };

        Self {
            cache_path,
            dict: RwLock::new(Arc::new(initial)),
            syncing: AtomicBool::new(false),
        }
    }

    pub fn snapshot(&self) -> Arc<ZhModDict> {
        self.dict
            .read()
            .map(|g| Arc::clone(&*g))
            .unwrap_or_else(|_| Arc::new(ZhModDict::builtin()))
    }

    pub fn status(&self) -> ZhDictStatus {
        let snap = self.snapshot();
        ZhDictStatus {
            entry_count: snap.entry_count(),
            source: snap.source.clone(),
            updated_at: snap.updated_at,
            syncing: self.syncing.load(Ordering::SeqCst),
        }
    }

    pub fn is_stale(&self) -> bool {
        let snap = self.snapshot();
        if snap.source != "community" {
            return true;
        }
        match snap.updated_at {
            Some(ts) => now_epoch().saturating_sub(ts) > CACHE_TTL_SECS,
            None => true,
        }
    }

    /// Spawn a silent background refresh if cache is missing or expired.
    pub fn maybe_spawn_background_sync(self: &Arc<Self>, client: reqwest::Client) {
        if !self.is_stale() {
            return;
        }
        if self
            .syncing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            let _guard = SyncingGuard(&mgr.syncing);
            let _ = mgr.fetch_and_apply_inner(&client, REMOTE_DICT_URLS).await;
        });
    }

    /// Manually refresh the community Chinese mod dictionary from mirror URLs.
    pub async fn refresh_from_remote(
        &self,
        client: &reqwest::Client,
    ) -> Result<ZhDictStatus, LauncherError> {
        self.refresh_from_urls(client, REMOTE_DICT_URLS).await
    }

    pub async fn refresh_from_urls(
        &self,
        client: &reqwest::Client,
        urls: &[&str],
    ) -> Result<ZhDictStatus, LauncherError> {
        if self
            .syncing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Ok(self.status());
        }
        let _guard = SyncingGuard(&self.syncing);
        self.fetch_and_apply_inner(client, urls).await?;
        Ok(ZhDictStatus {
            entry_count: self.snapshot().entry_count(),
            source: self.snapshot().source.clone(),
            updated_at: self.snapshot().updated_at,
            syncing: false,
        })
    }

    async fn fetch_and_apply_inner(
        &self,
        client: &reqwest::Client,
        urls: &[&str],
    ) -> Result<(), LauncherError> {
        let mut last_err: Option<String> = None;
        let mut downloaded_text: Option<String> = None;

        for url in urls {
            let resp = client
                .get(*url)
                .timeout(Duration::from_secs(20))
                .send()
                .await;
            match resp {
                Ok(r) if r.status().is_success() => match r.text().await {
                    Ok(body) if !body.trim().is_empty() => {
                        downloaded_text = Some(body);
                        break;
                    }
                    Ok(_) => last_err = Some(format!("{url}: 返回内容为空")),
                    Err(e) => last_err = Some(format!("{url}: 读取响应失败 ({e})")),
                },
                Ok(r) => last_err = Some(format!("{url}: HTTP {}", r.status().as_u16())),
                Err(e) => last_err = Some(format!("{url}: 请求失败 ({e})")),
            }
        }

        let csv_text = downloaded_text.ok_or_else(|| {
            LauncherError::Install(format!(
                "无法拉取社区中文 Mod 词库（已保留本地词库）: {}",
                last_err.unwrap_or_else(|| "未知网络错误".into())
            ))
        })?;

        let now = now_epoch();
        let cache_path = self.cache_path.clone();
        let parsed = tokio::task::spawn_blocking(move || -> Result<ZhModDict, LauncherError> {
            let dict = ZhModDict::from_csv_with_builtin(&csv_text, "community", Some(now));
            if dict.entry_count() < MIN_VALID_REMOTE_ENTRIES {
                return Err(LauncherError::Install(
                    "社区中文词库内容格式异常，有效词条过少".into(),
                ));
            }
            if let Some(parent) = cache_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let tmp_path = cache_path.with_extension("csv.tmp");
            std::fs::write(&tmp_path, csv_text.as_bytes())?;
            if cache_path.exists() {
                let _ = std::fs::remove_file(&cache_path);
            }
            std::fs::rename(&tmp_path, &cache_path)?;
            Ok(dict)
        })
        .await
        .map_err(|e| LauncherError::Internal(e.to_string()))??;

        if let Ok(mut guard) = self.dict.write() {
            *guard = Arc::new(parsed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn parses_rfc4180_csv_with_quotes_and_comments() {
        let fields = parse_csv_line(
            r#"42,my-mod,my-mod,"机械动力, 重制版","Create, ""Remastered""",CR,create;create_core"#,
        );
        assert_eq!(fields.len(), 7);
        assert_eq!(fields[1], "my-mod");
        assert_eq!(fields[3], "机械动力, 重制版");
        assert_eq!(fields[4], r#"Create, "Remastered""#);
        assert_eq!(fields[6], "create;create_core");
    }

    #[test]
    fn detects_cjk_and_plans_chinese_queries() {
        assert!(contains_cjk("机械动力"));
        assert!(contains_cjk("钠 sodium"));
        assert!(!contains_cjk("Sodium 1.21"));

        let dict = ZhModDict::builtin();

        // Exact mod match
        let plan = dict.plan_chinese_query("机械动力", RemoteContentSource::Modrinth);
        assert_eq!(plan.direct_slugs.first().map(String::as_str), Some("create"));
        assert!(plan.fallback_queries.iter().any(|q| q.eq_ignore_ascii_case("Create")));

        // Topic keyword match
        let minimap_plan = dict.plan_chinese_query("小地图", RemoteContentSource::Modrinth);
        assert!(minimap_plan
            .fallback_queries
            .iter()
            .any(|q| q.eq_ignore_ascii_case("minimap")));
        assert!(minimap_plan
            .direct_slugs
            .iter()
            .any(|s| s == "xaeros-minimap"));

        // Shader match
        let shader_plan = dict.plan_chinese_query("互补光影", RemoteContentSource::Modrinth);
        assert!(shader_plan
            .direct_slugs
            .iter()
            .any(|s| s == "complementary-reimagined"));
    }

    #[test]
    fn annotates_remote_and_local_items_with_chinese_titles() {
        let dict = ZhModDict::builtin();
        let mut hits = vec![
            RemoteContentHit {
                source: RemoteContentSource::Modrinth,
                project_id: "AANobbMI".into(),
                slug: "sodium".into(),
                title: "Sodium".into(),
                zh_title: None,
                description: "Fast renderer".into(),
                icon_url: None,
                author: "jellysquid3".into(),
                downloads: 1000,
                categories: vec![],
            },
            RemoteContentHit {
                source: RemoteContentSource::Modrinth,
                project_id: "unknown".into(),
                slug: "totally-unknown-mod-xyz".into(),
                title: "Totally Unknown Mod".into(),
                zh_title: None,
                description: "".into(),
                icon_url: None,
                author: "someone".into(),
                downloads: 1,
                categories: vec![],
            },
        ];
        dict.annotate_remote_hits(&mut hits);
        assert_eq!(hits[0].zh_title.as_deref(), Some("钠"));
        assert_eq!(hits[1].zh_title, None);

        let mut locals = vec![LocalContentItem {
            file_name: "create-1.20.1.jar".into(),
            display_name: "Create".into(),
            zh_title: None,
            version: Some("0.5.1".into()),
            mod_id: Some("create".into()),
            description: None,
            enabled: true,
            size_bytes: 100,
            sha1: "".into(),
            sha512: "".into(),
            modified_at: 0,
        }];
        dict.annotate_local_items(&mut locals);
        assert_eq!(locals[0].zh_title.as_deref(), Some("机械动力"));
    }

    #[tokio::test]
    async fn refreshes_community_csv_and_persists_cache() {
        let server = MockServer::start().await;
        let mut csv = String::from("# header\n");
        csv.push_str("100,custom-magic-cf,custom-magic-mr,魔法星辰,Starlight Magic,SM,starmagic\n");
        for i in 1..=120 {
            csv.push_str(&format!(
                "{},cf-mod-{},mr-mod-{},测试模组{},Test Mod {},TM{},testmod{}\n",
                200 + i,
                i,
                i,
                i,
                i,
                i,
                i
            ));
        }

        Mock::given(method("GET"))
            .and(path("/mod.csv"))
            .respond_with(ResponseTemplate::new(200).set_body_string(csv))
            .mount(&server)
            .await;

        let tmp = TempDir::new().unwrap();
        let cache_path = tmp.path().join("cache").join("mod_dict_zh.csv");
        let mgr = ZhDictManager::load_initial(cache_path.clone());
        assert_eq!(mgr.status().source, "builtin");

        let url = format!("{}/mod.csv", server.uri());
        let client = reqwest::Client::new();
        let status = mgr.refresh_from_urls(&client, &[&url]).await.unwrap();
        assert_eq!(status.source, "community");
        assert!(status.entry_count > 120);
        assert!(cache_path.is_file());

        // Community entry is searchable AND built-in shaders are still merged
        let snap = mgr.snapshot();
        let plan = snap.plan_chinese_query("魔法星辰", RemoteContentSource::Modrinth);
        assert_eq!(
            plan.direct_slugs.first().map(String::as_str),
            Some("custom-magic-mr")
        );
        assert_eq!(
            snap.lookup_remote_zh(
                RemoteContentSource::Modrinth,
                "complementary-reimagined",
                "Complementary Shaders - Reimagined"
            )
            .as_deref(),
            Some("互补光影·重制版")
        );

        // Reloading from disk picks up the community cache immediately
        let mgr2 = ZhDictManager::load_initial(cache_path);
        assert_eq!(mgr2.status().source, "community");
        assert_eq!(
            mgr2.snapshot()
                .lookup_remote_zh(
                    RemoteContentSource::Modrinth,
                    "custom-magic-mr",
                    "Starlight Magic"
                )
                .as_deref(),
            Some("魔法星辰")
        );
    }
}
