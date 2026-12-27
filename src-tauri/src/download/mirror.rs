use crate::config::models::DownloadSource;

pub const BMCLAPI_BASE: &str = "https://bmclapi2.bangbang93.com";

const REWRITE_RULES: &[(&str, &str)] = &[
    ("https://piston-meta.mojang.com/", "https://bmclapi2.bangbang93.com/"),
    ("https://piston-data.mojang.com/", "https://bmclapi2.bangbang93.com/"),
    ("https://launchermeta.mojang.com/", "https://bmclapi2.bangbang93.com/"),
    ("https://launcher.mojang.com/", "https://bmclapi2.bangbang93.com/"),
    ("https://resources.download.minecraft.net/", "https://bmclapi2.bangbang93.com/assets/"),
    ("https://libraries.minecraft.net/", "https://bmclapi2.bangbang93.com/maven/"),
    ("https://meta.fabricmc.net/", "https://bmclapi2.bangbang93.com/fabric-meta/"),
    ("https://maven.fabricmc.net/", "https://bmclapi2.bangbang93.com/maven/"),
    ("https://maven.minecraftforge.net/", "https://bmclapi2.bangbang93.com/maven/"),
    ("https://files.minecraftforge.net/maven/", "https://bmclapi2.bangbang93.com/maven/"),
    ("https://maven.neoforged.net/releases/", "https://bmclapi2.bangbang93.com/maven/"),
    ("https://authlib-injector.yushi.moe/", "https://bmclapi2.bangbang93.com/mirrors/authlib-injector/"),
];

pub fn rewrite_url(url: &str, source: DownloadSource) -> String {
    if source == DownloadSource::Official {
        return url.to_string();
    }
    for (prefix, replacement) in REWRITE_RULES {
        if let Some(rest) = url.strip_prefix(prefix) {
            return format!("{replacement}{rest}");
        }
    }
    url.to_string()
}

pub fn candidate_urls(official_url: &str, source: DownloadSource) -> Vec<String> {
    let rewritten = rewrite_url(official_url, source);
    if rewritten != official_url {
        vec![rewritten, official_url.to_string()]
    } else {
        vec![official_url.to_string()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_mojang_fabric_forge_neoforge_and_authlib_urls_for_bmclapi() {
        assert_eq!(
            rewrite_url(
                "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json"
        );
        assert_eq!(
            rewrite_url(
                "https://launchermeta.mojang.com/v1/packages/abc/1.21.json",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/v1/packages/abc/1.21.json"
        );
        assert_eq!(
            rewrite_url(
                "https://resources.download.minecraft.net/ab/abcdef",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/assets/ab/abcdef"
        );
        assert_eq!(
            rewrite_url(
                "https://libraries.minecraft.net/com/mojang/brigadier/1.0/brigadier-1.0.jar",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/maven/com/mojang/brigadier/1.0/brigadier-1.0.jar"
        );
        assert_eq!(
            rewrite_url(
                "https://meta.fabricmc.net/v2/versions/loader/1.21.4",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/fabric-meta/v2/versions/loader/1.21.4"
        );
        assert_eq!(
            rewrite_url(
                "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/maven/net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar"
        );
        assert_eq!(
            rewrite_url(
                "https://maven.minecraftforge.net/net/minecraftforge/forge/1.20.1-47.3.0/forge-1.20.1-47.3.0-installer.jar",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/maven/net/minecraftforge/forge/1.20.1-47.3.0/forge-1.20.1-47.3.0-installer.jar"
        );
        assert_eq!(
            rewrite_url(
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/21.4.1/neoforge-21.4.1-installer.jar",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/maven/net/neoforged/neoforge/21.4.1/neoforge-21.4.1-installer.jar"
        );
        assert_eq!(
            rewrite_url(
                "https://authlib-injector.yushi.moe/artifact/latest.json",
                DownloadSource::Bmclapi
            ),
            "https://bmclapi2.bangbang93.com/mirrors/authlib-injector/artifact/latest.json"
        );
        assert_eq!(
            candidate_urls(
                "https://libraries.minecraft.net/a/b.jar",
                DownloadSource::Official
            ),
            vec!["https://libraries.minecraft.net/a/b.jar".to_string()]
        );
    }
}
