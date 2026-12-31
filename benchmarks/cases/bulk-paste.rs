use rota::{model::Pair, request::paste_pairs};

#[test]
fn accepts_query_prefixes_on_each_pasted_line() {
    assert_eq!(
        paste_pairs("?a=1\r\n  ?a=2&empty=&label=x+y  \r\n plain=%2B"),
        [
            Pair::new("a", "1"),
            Pair::new("a", "2"),
            Pair::new("empty", ""),
            Pair::new("label", "x y"),
            Pair::new("plain", "+"),
        ],
    );
}
