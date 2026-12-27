use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum LauncherError {
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    #[error("网络请求失败: {0}")]
    Network(#[from] reqwest::Error),

    #[error("JSON 解析失败: {0}")]
    Json(#[from] serde_json::Error),

    #[error("压缩包处理失败: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("配置或参数无效: {0}")]
    InvalidInput(String),

    #[error("认证失败: {0}")]
    Auth(String),

    #[error("下载校验失败: {path} (期望 {expected}, 实际 {actual})")]
    ChecksumMismatch {
        path: String,
        expected: String,
        actual: String,
    },

    #[error("任务已取消")]
    Cancelled,

    #[error("Java 环境错误: {0}")]
    Java(String),

    #[error("安装失败: {0}")]
    Install(String),

    #[error("启动失败: {0}")]
    Launch(String),

    #[error("内部错误: {0}")]
    Internal(String),
}

impl LauncherError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Io(_) => "IO_ERROR",
            Self::Network(_) => "NETWORK_ERROR",
            Self::Json(_) => "JSON_ERROR",
            Self::Zip(_) => "ZIP_ERROR",
            Self::InvalidInput(_) => "INVALID_INPUT",
            Self::Auth(_) => "AUTH_ERROR",
            Self::ChecksumMismatch { .. } => "CHECKSUM_MISMATCH",
            Self::Cancelled => "CANCELLED",
            Self::Java(_) => "JAVA_ERROR",
            Self::Install(_) => "INSTALL_ERROR",
            Self::Launch(_) => "LAUNCH_ERROR",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }
}

#[derive(Serialize)]
struct SerializedError<'a> {
    code: &'static str,
    message: String,
    #[serde(skip)]
    _marker: std::marker::PhantomData<&'a ()>,
}

impl Serialize for LauncherError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let payload = SerializedError {
            code: self.code(),
            message: self.to_string(),
            _marker: std::marker::PhantomData,
        };
        payload.serialize(serializer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_serializes_code_and_message() {
        let err = LauncherError::Auth("token expired".to_string());
        let val = serde_json::to_value(&err).expect("should serialize");
        assert_eq!(val["code"], "AUTH_ERROR");
        assert!(val["message"].as_str().unwrap().contains("token expired"));
    }
}
