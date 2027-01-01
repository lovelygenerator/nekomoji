//! 解析の設定。

/// 解析の設定([`crate::parse_with`]・[`crate::parse_all_with`])。
///
/// [`ParseOptions::default`] から builder のメソッドで組み立てる。既定は [`crate::parse`] と同じ。
///
/// ```
/// use nekomoji::{parse_with, ErrorKind, ParseOptions};
///
/// let opts = ParseOptions::default().fonts(["hand", "mincho"]);
/// assert!(parse_with("[font hand]拝啓[/font]", &opts).is_ok());
/// let e = parse_with("[font maru]拝啓[/font]", &opts).unwrap_err();
/// assert_eq!(e.kind, ErrorKind::UnknownFont("maru".into()));
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct ParseOptions {
    /// `[font 名前]` に書ける書体の名前(描画側が登録した名前)。`None`(既定)はどの名前も通す。
    /// `Some` なら、無い名前を [`crate::ErrorKind::UnknownFont`] にする
    pub fonts: Option<Vec<String>>,
}

impl ParseOptions {
    /// `[font 名前]` に書ける書体の名前([`ParseOptions::fonts`])。
    #[must_use]
    pub fn fonts<I, S>(mut self, names: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.fonts = Some(names.into_iter().map(Into::into).collect());
        self
    }

    /// 書体の名前を受け付けるか。
    pub(crate) fn accepts_font(&self, name: &str) -> bool {
        self.fonts
            .as_ref()
            .map_or(true, |fs| fs.iter().any(|f| f == name))
    }
}
