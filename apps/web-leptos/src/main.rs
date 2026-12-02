#![forbid(unsafe_code)]

#[cfg(target_arch = "wasm32")]
mod api;
#[cfg(target_arch = "wasm32")]
mod screen;

#[cfg(any(test, target_arch = "wasm32"))]
fn visible_pages(page: i64, total: i64) -> std::ops::RangeInclusive<i64> {
    let start = (page - 2).clamp(1, (total - 4).max(1));
    start..=(start + 4).min(total)
}

#[cfg(target_arch = "wasm32")]
fn main() {
    leptos::mount::mount_to_body(screen::App);
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {}

#[cfg(test)]
mod tests {
    use super::visible_pages;

    #[test]
    fn keeps_the_same_five_page_window_at_both_ends() {
        assert_eq!(visible_pages(1, 14), 1..=5);
        assert_eq!(visible_pages(8, 14), 6..=10);
        assert_eq!(visible_pages(14, 14), 10..=14);
        assert_eq!(visible_pages(2, 3), 1..=3);
    }
}
