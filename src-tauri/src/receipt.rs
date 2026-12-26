use crate::db::models::DailyCloseoutSummary;

/// Pure-ASCII currency formatting for ESC/POS thermal printers so budget
/// units never emit garbled glyphs for `₱`.
#[allow(dead_code)]
pub fn format_php_ascii(centavos: i64) -> String {
    let negative = centavos < 0;
    let abs = centavos.unsigned_abs();
    let major = abs / 100;
    let minor = abs % 100;

    let major_str = major.to_string();
    let mut with_commas = String::with_capacity(major_str.len() + major_str.len() / 3);
    for (idx, ch) in major_str.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let formatted_major: String = with_commas.chars().rev().collect();

    if negative {
        format!("-PHP {formatted_major}.{minor:02}")
    } else {
        format!("PHP {formatted_major}.{minor:02}")
    }
}

/// Deterministic word-wrapping helper guaranteeing no returned line exceeds `width` chars.
#[allow(dead_code)]
pub fn wrap_line(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }

    let mut lines = Vec::new();
    for raw_line in text.split('\n') {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut current = String::new();
        for word in trimmed.split_whitespace() {
            let word_len = word.chars().count();
            if word_len > width {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                let chars: Vec<char> = word.chars().collect();
                for chunk in chars.chunks(width) {
                    let s: String = chunk.iter().collect();
                    if chunk.len() == width {
                        lines.push(s);
                    } else {
                        current = s;
                    }
                }
                continue;
            }

            if current.is_empty() {
                current.push_str(word);
            } else if current.chars().count() + 1 + word_len <= width {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
            }
        }

        if !current.is_empty() {
            lines.push(current);
        }
    }

    lines
}

/// Aligns `left` and `right` values inside an exact `width`-column line.
#[allow(dead_code)]
pub fn format_two_col(left: &str, right: &str, width: usize) -> String {
    let right_len = right.chars().count();
    if right_len >= width {
        return right.chars().take(width).collect();
    }

    let max_left = width - right_len - 1;
    let left_trimmed: String = if left.chars().count() > max_left {
        left.chars().take(max_left).collect()
    } else {
        left.to_string()
    };

    let padding = width - left_trimmed.chars().count() - right_len;
    format!("{left_trimmed}{}{right}", " ".repeat(padding))
}

/// Formats an end-of-day counter closeout X-Read slip in pure ASCII constrained
/// to `width` columns (`32` for 58mm, `48` for 80mm).
#[allow(dead_code)]
pub fn format_daily_closeout_tape(
    business_name: &str,
    summary: &DailyCloseoutSummary,
    width: usize,
) -> String {
    let divider = "-".repeat(width);
    let mut lines: Vec<String> = Vec::new();

    for line in wrap_line(business_name, width) {
        lines.push(line);
    }
    for line in wrap_line("DAILY COUNTER CLOSEOUT (X-READ)", width) {
        lines.push(line);
    }
    lines.push(format_two_col("Date", &summary.date_iso, width));
    lines.push(divider.clone());

    lines.push(format_two_col(
        "TOTAL COLLECTED",
        &format_php_ascii(summary.total_collected_centavos),
        width,
    ));
    lines.push(format_two_col(
        "Payments",
        &summary.payment_count.to_string(),
        width,
    ));
    lines.push(divider.clone());

    for entry in &summary.by_method {
        let label = format!("{} ({})", entry.method.to_uppercase(), entry.count);
        lines.push(format_two_col(
            &label,
            &format_php_ascii(entry.total_centavos),
            width,
        ));
    }

    lines.push(divider.clone());
    lines.push(format_two_col(
        "Gross Billed",
        &format_php_ascii(summary.total_gross_centavos),
        width,
    ));
    if summary.total_vat_exempt_centavos > 0 {
        lines.push(format_two_col(
            "VAT Exempt",
            &format!("-{}", format_php_ascii(summary.total_vat_exempt_centavos)),
            width,
        ));
    }
    if summary.total_discount_centavos > 0 {
        lines.push(format_two_col(
            "Discounts",
            &format!("-{}", format_php_ascii(summary.total_discount_centavos)),
            width,
        ));
    }
    lines.push(format_two_col(
        "Net Billed",
        &format_php_ascii(summary.total_net_billed_centavos),
        width,
    ));

    if summary.pending_payment_count > 0 || summary.provisional_payment_count > 0 {
        lines.push(divider);
        let note = format!(
            "Includes {} unsynced / {} provisional payment(s).",
            summary.pending_payment_count, summary.provisional_payment_count
        );
        for line in wrap_line(&note, width) {
            lines.push(line);
        }
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::{DiscountBreakdown, PaymentMethodBreakdown};

    #[test]
    fn format_php_ascii_uses_ascii_php_prefix_without_peso_glyph() {
        let formatted = format_php_ascii(125050);
        assert_eq!(formatted, "PHP 1,250.50");
        assert!(formatted.is_ascii());
        assert!(!formatted.contains('₱'));

        assert_eq!(format_php_ascii(0), "PHP 0.00");
        assert_eq!(format_php_ascii(-20000), "-PHP 200.00");
        assert_eq!(format_php_ascii(123456789), "PHP 1,234,567.89");
    }

    #[test]
    fn wrap_line_respects_32_and_48_column_limits() {
        let text = "Acknowledgment Receipt — Supplementary proof of payment only. Not an Official BIR Sales/Service Invoice.";

        for width in [32usize, 48usize] {
            let wrapped = wrap_line(text, width);
            assert!(!wrapped.is_empty());
            for line in &wrapped {
                assert!(
                    line.chars().count() <= width,
                    "line exceeded width {width}: {line:?}"
                );
            }
        }
    }

    #[test]
    fn format_two_col_aligns_to_exact_width() {
        let line_32 = format_two_col("Tooth Extraction & Cleaning Very Long", "PHP 1,120.00", 32);
        assert_eq!(line_32.chars().count(), 32);
        assert!(line_32.ends_with("PHP 1,120.00"));
        assert!(line_32.is_ascii());

        let line_48 = format_two_col("Net Payable", "PHP 800.00", 48);
        assert_eq!(line_48.chars().count(), 48);
        assert!(line_48.ends_with("PHP 800.00"));
    }

    #[test]
    fn daily_closeout_tape_respects_32_and_48_columns_and_ascii_php() {
        let summary = DailyCloseoutSummary {
            date_iso: "2026-12-27".to_string(),
            currency: "PHP".to_string(),
            total_collected_centavos: 160000,
            payment_count: 3,
            by_method: vec![
                PaymentMethodBreakdown {
                    method: "cash".to_string(),
                    count: 2,
                    total_centavos: 110000,
                },
                PaymentMethodBreakdown {
                    method: "gcash".to_string(),
                    count: 1,
                    total_centavos: 50000,
                },
            ],
            service_record_count: 2,
            total_gross_centavos: 212000,
            total_vat_exempt_centavos: 12000,
            total_discount_centavos: 40000,
            discounts_by_type: vec![DiscountBreakdown {
                discount_type: "senior_citizen".to_string(),
                count: 1,
                total_centavos: 20000,
            }],
            total_net_billed_centavos: 160000,
            synced_payment_count: 1,
            pending_payment_count: 2,
            provisional_payment_count: 2,
        };

        for width in [32usize, 48usize] {
            let tape = format_daily_closeout_tape("Smile Craft Clinic", &summary, width);
            assert!(tape.is_ascii());
            assert!(!tape.contains('₱'));
            assert!(tape.contains("PHP 1,600.00"));
            assert!(tape.contains("unsynced"));
            for line in tape.lines() {
                assert!(
                    line.chars().count() <= width,
                    "closeout line exceeded {width} chars: {line:?}"
                );
            }
        }
    }
}
