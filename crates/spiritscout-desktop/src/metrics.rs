// SPDX-FileCopyrightText: 2026 luofengsa and contributors
// SPDX-License-Identifier: Apache-2.0

//! 系统资源指标的显示名称与可读数值。
//!
//! 后端字段名保持稳定；这里只处理界面显示，不改变 `GET /api/system/resources`
//! 返回的数据，也不影响仪表盘使用的原始指标键。

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
const MIB: f64 = 1024.0 * 1024.0;

fn localized_bool(raw: &str, yes: &str, no: &str) -> String {
    match raw {
        "是" | "true" => yes.to_owned(),
        "否" | "false" => no.to_owned(),
        _ => raw.to_owned(),
    }
}

fn percent(raw: &str) -> Option<String> {
    let value = raw.parse::<f64>().ok()?;
    value.is_finite().then(|| format!("{value:.1}%"))
}

fn memory(raw: &str) -> Option<String> {
    let bytes = raw.parse::<f64>().ok()?;
    if !bytes.is_finite() || bytes < 0.0 {
        return None;
    }
    if bytes >= GIB {
        Some(format!("{:.2} GB", bytes / GIB))
    } else {
        Some(format!("{:.1} MB", bytes / MIB))
    }
}

/// 将 Unix 秒转换为 UTC 日期时间（公历只读算法，不依赖本地时区数据库）。
fn utc_timestamp(raw: &str) -> Option<String> {
    let seconds = raw.parse::<f64>().ok()?;
    if !seconds.is_finite() || !(0.0..=253_402_300_799.0).contains(&seconds) {
        return None;
    }
    let total = seconds.floor() as i64;
    let days = total.div_euclid(86_400);
    let time = total.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = time / 3_600;
    let minute = time % 3_600 / 60;
    let second = time % 60;
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02} UTC"
    ))
}

/// Howard Hinnant 的 civil_from_days 算法；输入是距 1970-01-01 的天数。
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

/// 记住计算方式：资源页用 `flatten` 展平，它已把 JSON 布尔值变成「是 / 否」。
/// 同时兼容 `/api/dashboard` 内嵌的 `resources.*` 前缀。
pub(crate) fn localize_metric(key: &str, raw: &str) -> (String, String) {
    let normalized = key.strip_prefix("resources.").unwrap_or(key);
    let label = match normalized {
        "available" => "资源监控可用",
        "sampled_at" => "采样时间（UTC）",
        "system.cpu_percent" => "系统 CPU 使用率",
        "system.memory_total" => "系统内存总量",
        "system.memory_used" => "系统已用内存",
        "system.memory_available" => "系统可用内存",
        "system.memory_percent" => "系统内存使用率",
        "application.cpu_percent" => "灵枢 CPU 使用率",
        "application.memory_rss" => "灵枢内存占用",
        "application.process_count" => "灵枢进程数量",
        "application.partial" => "灵枢资源统计完整",
        _ => return (key.to_owned(), raw.to_owned()),
    };
    let value = match normalized {
        "available" => localized_bool(raw, "可用", "不可用"),
        "sampled_at" => utc_timestamp(raw).unwrap_or_else(|| raw.to_owned()),
        "system.cpu_percent" | "system.memory_percent" | "application.cpu_percent" => {
            percent(raw).unwrap_or_else(|| raw.to_owned())
        }
        "system.memory_total"
        | "system.memory_used"
        | "system.memory_available"
        | "application.memory_rss" => memory(raw).unwrap_or_else(|| raw.to_owned()),
        "application.process_count" => raw
            .parse::<u64>()
            .map(|count| format!("{count} 个进程"))
            .unwrap_or_else(|_| raw.to_owned()),
        "application.partial" => localized_bool(raw, "是", "否"),
        _ => raw.to_owned(),
    };
    (label.to_owned(), value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_metrics_use_readable_labels_and_units() {
        assert_eq!(
            localize_metric("system.cpu_percent", "12.345"),
            ("系统 CPU 使用率".to_owned(), "12.3%".to_owned())
        );
        assert_eq!(
            localize_metric("system.memory_total", "17179869184"),
            ("系统内存总量".to_owned(), "16.00 GB".to_owned())
        );
        assert_eq!(
            localize_metric("application.memory_rss", "536870912"),
            ("灵枢内存占用".to_owned(), "512.0 MB".to_owned())
        );
        assert_eq!(
            localize_metric("system.memory_percent", "42.46"),
            ("系统内存使用率".to_owned(), "42.5%".to_owned())
        );
    }

    #[test]
    fn application_and_status_rows_are_localized() {
        assert_eq!(
            localize_metric("available", "是"),
            ("资源监控可用".to_owned(), "可用".to_owned())
        );
        assert_eq!(
            localize_metric("available", "false"),
            ("资源监控可用".to_owned(), "不可用".to_owned())
        );
        assert_eq!(
            localize_metric("application.cpu_percent", "3.21"),
            ("灵枢 CPU 使用率".to_owned(), "3.2%".to_owned())
        );
        assert_eq!(
            localize_metric("application.process_count", "1"),
            ("灵枢进程数量".to_owned(), "1 个进程".to_owned())
        );
        assert_eq!(
            localize_metric("application.partial", "否"),
            ("灵枢资源统计完整".to_owned(), "否".to_owned())
        );
    }

    #[test]
    fn sampled_at_is_a_utc_datetime() {
        assert_eq!(
            localize_metric("sampled_at", "1704067200.75"),
            (
                "采样时间（UTC）".to_owned(),
                "2024-01-01 00:00:00 UTC".to_owned()
            )
        );
        assert_eq!(
            localize_metric("sampled_at", "1766376000.25"),
            (
                "采样时间（UTC）".to_owned(),
                "2025-12-22 04:00:00 UTC".to_owned()
            )
        );
    }

    #[test]
    fn unknown_metrics_and_malformed_values_keep_the_raw_text() {
        assert_eq!(
            localize_metric("custom.total", "42"),
            ("custom.total".to_owned(), "42".to_owned())
        );
        assert_eq!(
            localize_metric("system.cpu_percent", "—"),
            ("系统 CPU 使用率".to_owned(), "—".to_owned())
        );
        assert_eq!(
            localize_metric("sampled_at", "-1"),
            ("采样时间（UTC）".to_owned(), "-1".to_owned())
        );
    }
}
