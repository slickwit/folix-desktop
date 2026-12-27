use crate::db::models::{CounterSaleRecord, DailyCloseoutSummary};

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
    if summary.completed_slips_count > 0 || summary.voided_slips_count > 0 {
        lines.push(format_two_col(
            "Service Revenue",
            &format_php_ascii(summary.service_revenue_centavos),
            width,
        ));
        lines.push(format_two_col(
            "Retail Revenue",
            &format_php_ascii(summary.retail_revenue_centavos),
            width,
        ));
        lines.push(format_two_col(
            "Counter Slips",
            &format!(
                "{} ok / {} void",
                summary.completed_slips_count, summary.voided_slips_count
            ),
            width,
        ));
    }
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

/// Pure-ASCII center alignment inside `width` columns.
#[allow(dead_code)]
fn center_line(text: &str, width: usize) -> String {
    let trimmed: String = text.trim().chars().take(width).collect();
    let len = trimmed.chars().count();
    let pad = width.saturating_sub(len) / 2;
    format!("{}{trimmed}", " ".repeat(pad))
}

#[allow(dead_code)]
fn sanitize_ascii(text: &str) -> String {
    let replaced = text
        .replace('₱', "PHP ")
        .replace(['—', '–'], "-")
        .replace(['•', '·'], "-")
        .replace(['“', '”'], "\"")
        .replace(['‘', '’'], "'");
    replaced
        .chars()
        .filter(|c| c.is_ascii() && (*c == '\n' || !c.is_control()))
        .collect()
}

/// Formats a BIR EOPT-compliant pure-ASCII thermal Order / Acknowledgment Slip
/// constrained to `width` columns (`32` for 58mm, `48` for 80mm).
#[allow(dead_code)]
pub fn format_counter_order_slip_tape(
    business_name: &str,
    business_address: Option<&str>,
    business_phone: Option<&str>,
    sale: &CounterSaleRecord,
    width: usize,
) -> String {
    let divider = "-".repeat(width);
    let mut lines: Vec<String> = Vec::new();

    for line in wrap_line(&sanitize_ascii(business_name), width) {
        lines.push(center_line(&line, width));
    }
    if let Some(addr) = business_address.map(str::trim).filter(|s| !s.is_empty()) {
        for line in wrap_line(&sanitize_ascii(addr), width) {
            lines.push(center_line(&line, width));
        }
    }
    if let Some(phone) = business_phone.map(str::trim).filter(|s| !s.is_empty()) {
        lines.push(center_line(&sanitize_ascii(phone), width));
    }
    let tax_label = if sale.tax_status_snapshot == "vat" {
        "VAT-Registered"
    } else {
        "Non-VAT"
    };
    lines.push(center_line(tax_label, width));
    lines.push(divider.clone());

    for line in wrap_line("ORDER / ACKNOWLEDGMENT SLIP", width) {
        lines.push(center_line(&line, width));
    }

    let is_provisional = sale
        .slip_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .is_none();

    if is_provisional {
        lines.push(center_line("[PROVISIONAL - OFFLINE]", width));
    }

    if sale.status == "voided" {
        lines.push(center_line("*** VOIDED ***", width));
        if let Some(reason) = sale.void_reason.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            for line in wrap_line(&format!("Reason: {}", sanitize_ascii(reason)), width) {
                lines.push(line);
            }
        }
    }

    lines.push(divider.clone());

    let slip_no = sale
        .slip_number
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(sale.provisional_slip_number.as_deref())
        .unwrap_or("PENDING");
    lines.push(format_two_col("Slip #", &sanitize_ascii(slip_no), width));

    let date_label = if sale.completed_at.len() >= 16 {
        sale.completed_at[..16].replace('T', " ")
    } else {
        sale.completed_at.clone()
    };
    lines.push(format_two_col("Date", &sanitize_ascii(&date_label), width));

    if let Some(cashier) = sale.cashier_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        lines.push(format_two_col("Cashier", &sanitize_ascii(cashier), width));
    }

    let customer = sale
        .client_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Walk-In Customer");
    lines.push(format_two_col("Client", &sanitize_ascii(customer), width));
    lines.push(divider.clone());

    for item in &sale.items {
        let desc = sanitize_ascii(&item.description);
        let total_str = format_php_ascii(item.line_total_centavos);
        lines.push(format_two_col(&desc, &total_str, width));
        let detail = if item.item_type == "service_record" {
            "  Visit balance settlement".to_string()
        } else {
            format!(
                "  {} x {}",
                item.quantity,
                format_php_ascii(item.unit_price_centavos)
            )
        };
        for line in wrap_line(&detail, width) {
            lines.push(line);
        }
    }
    lines.push(divider.clone());

    if sale.retail_gross_centavos > 0 {
        lines.push(format_two_col(
            "Retail Subtotal",
            &format_php_ascii(sale.retail_gross_centavos),
            width,
        ));
    }
    if sale.retail_vat_exempt_centavos > 0 {
        lines.push(format_two_col(
            "Less 12% VAT",
            &format!("-{}", format_php_ascii(sale.retail_vat_exempt_centavos)),
            width,
        ));
    }
    if sale.retail_discount_centavos > 0 {
        let disc_label = match sale.discount_type.as_str() {
            "senior_citizen" => "Less SC 20%",
            "pwd" => "Less PWD 20%",
            "percentage" => "Less Promo %",
            "fixed" => "Less Fixed Disc",
            _ => "Less Discount",
        };
        lines.push(format_two_col(
            disc_label,
            &format!("-{}", format_php_ascii(sale.retail_discount_centavos)),
            width,
        ));
    }
    if let Some(id_no) = sale.osca_pwd_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        lines.push(format_two_col("OSCA/PWD ID", &sanitize_ascii(id_no), width));
    }
    if sale.service_settlement_centavos > 0 {
        lines.push(format_two_col(
            "Visits Settled",
            &format_php_ascii(sale.service_settlement_centavos),
            width,
        ));
    }
    lines.push(format_two_col(
        "GRAND TOTAL",
        &format_php_ascii(sale.grand_total_centavos),
        width,
    ));
    lines.push(divider.clone());

    for pay in &sale.payments {
        let method_label = match pay.method.as_str() {
            "cash" => "CASH".to_string(),
            "gcash" => "GCASH".to_string(),
            "card" => "CARD".to_string(),
            "bank_transfer" => "BANK TRANSFER".to_string(),
            "hmo" => "HMO".to_string(),
            other => sanitize_ascii(other).to_uppercase(),
        };
        lines.push(format_two_col(
            &method_label,
            &format_php_ascii(pay.amount_centavos),
            width,
        ));
        if pay.method == "cash"
            && let Some(tendered) = pay.tendered_centavos
            && tendered > pay.amount_centavos
        {
            lines.push(format_two_col(
                "  Tendered",
                &format_php_ascii(tendered),
                width,
            ));
        }
        if let Some(ref_no) = pay.reference_no.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            lines.push(format_two_col("  Ref #", &sanitize_ascii(ref_no), width));
        }
    }
    if sale.change_centavos > 0 {
        lines.push(format_two_col(
            "CHANGE",
            &format_php_ascii(sale.change_centavos),
            width,
        ));
    }

    lines.push(divider);
    for line in wrap_line(
        "THIS DOCUMENT IS NOT VALID FOR CLAIM OF INPUT TAX.",
        width,
    ) {
        lines.push(center_line(&line, width));
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::models::{
        CounterSaleItemRecord, CounterSalePaymentRecord, DiscountBreakdown, PaymentMethodBreakdown,
    };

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
            service_revenue_centavos: 110000,
            retail_revenue_centavos: 50000,
            completed_slips_count: 1,
            voided_slips_count: 0,
            pending_counter_sales_count: 0,
        };

        for width in [32usize, 48usize] {
            let tape = format_daily_closeout_tape("Smile Craft Clinic", &summary, width);
            assert!(tape.is_ascii());
            assert!(!tape.contains('₱'));
            assert!(tape.contains("PHP 1,600.00"));
            assert!(tape.contains("unsynced"));
            assert!(tape.contains("Retail Revenue"));
            assert!(tape.contains("Service Revenue"));
            for line in tape.lines() {
                assert!(
                    line.chars().count() <= width,
                    "closeout line exceeded {width} chars: {line:?}"
                );
            }
        }
    }

    #[test]
    fn counter_order_slip_tape_respects_32_and_48_columns_and_eopt_notice() {
        let sale = CounterSaleRecord {
            id: "sale-local-1".to_string(),
            server_id: None,
            organization_id: "org-1".to_string(),
            client_id: Some("c-1".to_string()),
            client_name: Some("Lola Nena Reyes".to_string()),
            client_phone: Some("09171234567".to_string()),
            user_id: Some("u-1".to_string()),
            cashier_name: Some("Front Desk".to_string()),
            idempotency_key: Some("cs-1".to_string()),
            slip_number: None,
            provisional_slip_number: Some("PROV-SLIP-20261227-ABCD".to_string()),
            status: "voided".to_string(),
            retail_gross_centavos: 112000,
            retail_vat_exempt_centavos: 12000,
            retail_discount_centavos: 20000,
            retail_net_centavos: 80000,
            service_settlement_centavos: 50000,
            grand_total_centavos: 130000,
            total_paid_centavos: 130000,
            change_centavos: 20000,
            discount_type: "senior_citizen".to_string(),
            discount_value: Some(20.0),
            osca_pwd_id: Some("OSCA-9988".to_string()),
            tax_status_snapshot: "vat".to_string(),
            notes: None,
            completed_at: "2026-12-27T10:30:00Z".to_string(),
            voided_at: Some("2026-12-27T10:35:00Z".to_string()),
            voided_by: Some("u-1".to_string()),
            void_reason: Some("Customer changed mind".to_string()),
            sync_status: "pending".to_string(),
            updated_at: "2026-12-27T10:35:00Z".to_string(),
            items: vec![
                CounterSaleItemRecord {
                    id: "i-1".to_string(),
                    counter_sale_id: "sale-local-1".to_string(),
                    item_type: "product".to_string(),
                    product_id: Some("p-1".to_string()),
                    service_record_id: None,
                    description: "Electric Toothbrush Kit".to_string(),
                    sku_snapshot: Some("ETB-01".to_string()),
                    unit_snapshot: Some("box".to_string()),
                    quantity: 1,
                    unit_price_centavos: 112000,
                    unit_cost_centavos: 50000,
                    line_total_centavos: 112000,
                },
                CounterSaleItemRecord {
                    id: "i-2".to_string(),
                    counter_sale_id: "sale-local-1".to_string(),
                    item_type: "service_record".to_string(),
                    product_id: None,
                    service_record_id: Some("sr-1".to_string()),
                    description: "Consultation Follow-Up".to_string(),
                    sku_snapshot: None,
                    unit_snapshot: Some("visit".to_string()),
                    quantity: 1,
                    unit_price_centavos: 50000,
                    unit_cost_centavos: 0,
                    line_total_centavos: 50000,
                },
            ],
            payments: vec![
                CounterSalePaymentRecord {
                    id: "sp-1".to_string(),
                    counter_sale_id: "sale-local-1".to_string(),
                    method: "cash".to_string(),
                    amount_centavos: 80000,
                    tendered_centavos: Some(100000),
                    change_centavos: 20000,
                    reference_no: None,
                },
                CounterSalePaymentRecord {
                    id: "sp-2".to_string(),
                    counter_sale_id: "sale-local-1".to_string(),
                    method: "gcash".to_string(),
                    amount_centavos: 50000,
                    tendered_centavos: Some(50000),
                    change_centavos: 0,
                    reference_no: Some("GC-12345".to_string()),
                },
            ],
        };

        for width in [32usize, 48usize] {
            let tape = format_counter_order_slip_tape(
                "Smile Craft Clinic",
                Some("123 Ayala Ave, Makati City"),
                Some("0917-555-0100"),
                &sale,
                width,
            );
            assert!(tape.is_ascii());
            assert!(!tape.contains('₱'));
            assert!(tape.contains("ORDER / ACKNOWLEDGMENT SLIP"));
            assert!(tape.contains("[PROVISIONAL - OFFLINE]"));
            assert!(tape.contains("*** VOIDED ***"));
            assert!(tape.contains("Customer changed mind"));
            assert!(tape.contains("PHP 1,300.00"));
            assert!(tape.contains("PHP 200.00"));
            assert!(tape.contains("OSCA-9988"));
            let collapsed = tape.lines().map(str::trim).collect::<Vec<_>>().join(" ");
            assert!(collapsed.contains("THIS DOCUMENT IS NOT VALID FOR CLAIM OF INPUT TAX."));
            for line in tape.lines() {
                assert!(
                    line.chars().count() <= width,
                    "order slip line exceeded {width} chars: {line:?}"
                );
            }
        }
    }
}
