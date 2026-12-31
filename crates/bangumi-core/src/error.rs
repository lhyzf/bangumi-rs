//! Structured errors shared by every layer; the UI translates them at the
//! presentation boundary.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum CoreError {
    /// Network transport failure.
    Http(String),
    /// Response did not match the expected model.
    Parse(String),
    /// Not logged in, or the refresh token expired.
    Unauthorized,
    /// HTTP 401 during a call: the caller should refresh the token and retry.
    StatusUnauthorized,
    /// The access token was refreshed mid-flight; retry the request.
    TokenRefreshed,
    /// The API answered with an application-level error.
    Api(String),
    /// No usable detail record, including an error envelope returned with HTTP 200.
    SubjectUnavailable,
    /// No network connection.
    Offline,
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(e) => write!(f, "网络请求失败：{e}"),
            Self::Parse(e) => write!(f, "数据解析失败：{e}"),
            Self::Unauthorized => write!(f, "登录已过期，请重新登录。"),
            Self::StatusUnauthorized => write!(f, "登录凭证已过期。"),
            Self::TokenRefreshed => write!(f, "登录状态已更新，请重试。"),
            Self::Api(e) => write!(f, "{e}"),
            Self::SubjectUnavailable => write!(f, "条目不存在或当前账号无权查看。"),
            Self::Offline => write!(f, "无网络连接！"),
        }
    }
}

impl std::error::Error for CoreError {}
