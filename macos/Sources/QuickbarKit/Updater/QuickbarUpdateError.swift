import Foundation

public enum QuickbarUpdateError: Error, Equatable, Sendable {
    case network(String)
    case httpStatus(Int)
    case decodeFailed(String)
    case invalidVersion(String)
    case unsupportedManifest(String)
    case missingPlatform(String)
    case upToDate(String)
    case notNewer(current: String, latest: String)
    case signatureInvalid(String)
    case checksumMismatch
    case extractFailed(String)
    case bundleValidationFailed(String)
    case codesignFailed(String)
    case permissionDenied(String)
    case translocated
    case notAppBundle(String)
    case helperFailed(String)
    case cancelled
    case insecureDownloadURL(String)

    public var localizedDescription: String {
        chineseMessage
    }

    public var chineseMessage: String {
        switch self {
        case .network(let detail):
            return "网络错误：\(detail)"
        case .httpStatus(let code):
            return "服务器返回 HTTP \(code)"
        case .decodeFailed(let detail):
            return "无法解析更新信息：\(detail)"
        case .invalidVersion(let raw):
            return "版本号无效：\(raw)"
        case .unsupportedManifest(let detail):
            return detail
        case .missingPlatform(let key):
            return "更新清单缺少平台 \(key)"
        case .upToDate(let version):
            return "当前已是最新版本 v\(version)"
        case .notNewer(let current, let latest):
            return "远程版本 v\(latest) 不高于当前 v\(current)"
        case .signatureInvalid(let detail):
            return "签名校验失败：\(detail)"
        case .checksumMismatch:
            return "下载文件校验和不匹配（可能已损坏或被篡改）"
        case .extractFailed(let detail):
            return "解压更新包失败：\(detail)"
        case .bundleValidationFailed(let detail):
            return "更新包内容校验失败：\(detail)"
        case .codesignFailed(let detail):
            return "代码签名校验失败：\(detail)"
        case .permissionDenied(let detail):
            return "没有写入权限：\(detail)。请将 Quickbar 拖入「应用程序」后重试，或手动下载 DMG。"
        case .translocated:
            return "当前从隔离/临时位置运行（App Translocation），无法自动更新。请先将 Quickbar 复制到「应用程序」文件夹，或手动下载 DMG。"
        case .notAppBundle(let path):
            return "当前运行路径不是 .app 包：\(path)。请手动下载 DMG 安装。"
        case .helperFailed(let detail):
            return "安装助手失败：\(detail)"
        case .cancelled:
            return "已取消更新"
        case .insecureDownloadURL(let url):
            return "拒绝非安全下载地址：\(url)"
        }
    }
}
