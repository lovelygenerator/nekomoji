//! 組み直したレイアウトの文字送りへ、進み具合を引き継ぐ。

use super::output::StepKind;
use super::Reveal;
use crate::markup::TextEvent;

/// 台本に書いた出来事か。引き継ぎで、もう一度出したり出し忘れたりしないように数える。
fn is_event(kind: &StepKind) -> bool {
    matches!(kind, StepKind::Emit(e) if e.is_cue())
}

impl TextEvent {
    /// 台本に書いた出来事(voice・se・event)か。入力待ち・終了・文字送りの音は含まない。
    pub(super) fn is_cue(&self) -> bool {
        !matches!(
            self,
            TextEvent::Blip(_) | TextEvent::WaitInput | TextEvent::WaitClick | TextEvent::Finished
        )
    }
}

impl Reveal {
    /// 同じ台本を組み直したときに、前の文字送り `old` の進み具合を引き継ぐ。
    ///
    /// 窓の大きさ・字の大きさなどを変えて [`Layout`](crate::Layout) を組み直すと、自動改ページ
    /// ([`LayoutOptions::max_lines`](crate::LayoutOptions::max_lines))の位置が変わる。[`Reveal::restore`] は
    /// ページの番号と時刻で戻すので、そのとき別の場所へ移ってしまう。こちらは本文の先頭から数えた
    /// 文字の位置で合わせるので、表示済みの最後の文字が同じになる。新しい `Reveal` を作った直後に呼ぶ。
    ///
    /// - 前のページの終わりで入力を待っていても、新しいページに続きの文字があれば、続きを出し始める
    /// - 出来事(voice など)は、もう出たものは繰り返さず、まだのものは後で出る
    /// - ページ割りも時刻も変わらないときは、`[l]` で待った長さまで同じ状態になる
    ///
    /// 台本と変数は前と同じにすること。本文の文字の数が違うときは何もせず `false` を返す。
    ///
    /// ```
    /// use nekomoji::{parse, CellMetrics, Layout, LayoutOptions, Reveal, RevealOptions, Vars};
    /// let script = parse("あいうえおかきくけこ").unwrap();
    /// let build = |width: f32| {
    ///     let opts = LayoutOptions::default().max_width(width).max_lines(1);
    ///     Layout::build(&script, &CellMetrics, &opts, &Vars::new())
    /// };
    /// let mut reveal = Reveal::new(&build(3.0), RevealOptions::default());
    /// reveal.skip(); // あいう
    /// reveal.proceed();
    /// reveal.skip(); // えおか(2 ページ目)
    /// let old = reveal;
    /// let mut reveal = Reveal::new(&build(8.0), RevealOptions::default());
    /// assert!(reveal.resume_from(&old));
    /// assert_eq!((reveal.page(), reveal.visible_count()), (0, 6)); // 1 ページ目の「か」まで
    /// ```
    pub fn resume_from(&mut self, old: &Reveal) -> bool {
        let total = |r: &Reveal| r.appear.iter().map(Vec::len).sum::<usize>();
        if total(self) != total(old) {
            return false;
        }
        if self.timelines == old.timelines {
            self.page = old.page;
            self.time = old.time;
            self.next = old.next;
            self.shown = old.shown;
            self.waiting = old.waiting;
            self.finished = old.finished;
            self.skipped = old.skipped;
            self.resumed.clone_from(&old.resumed);
            self.muted = old.muted;
            return true;
        }

        // 本文の先頭から数えた、表示済みの文字の数
        let at = old.page_base(old.page) + old.shown;
        // `at` 番目の文字の前の `[l]` から、もう進んだか。`[l]` が無くても、ページの頭なら前のページの
        // 終わりで待ち終えている
        let passed = match old.page_clicks().iter().position(|c| c.glyph == old.shown) {
            Some(k) => k < old.resumed.len(),
            None => old.shown == 0,
        };
        let (mut page, mut shown) = self.page_for(old, at, passed || old.shown == 0);
        // まだ出していない出来事が前のページ(自動改ページでできた、空行だけのページなど)にあれば、
        // 飛ばさないようにそこへ戻る
        let emitted = old.events_at(at, old.page, old.next) + old.muted;
        while page > 0 && shown == 0 && self.events_at(at, page, 0) > emitted {
            page -= 1;
            shown = self.appear[page].len();
        }

        // 表示済みの最後の文字の後ろから、もう済んだこと(音・出来事・進んだ `[l]`)を飛ばす
        let mut events = emitted.saturating_sub(self.events_at(at, page, 0));
        let steps = &self.timelines[page];
        let mut next = match shown.checked_sub(1) {
            Some(last) => steps
                .iter()
                .position(|s| s.kind == StepKind::Show(last))
                .map_or(0, |i| i + 1),
            None => 0,
        };
        while let Some(step) = steps.get(next) {
            match &step.kind {
                StepKind::Emit(TextEvent::Blip(_)) => {}
                StepKind::Emit(TextEvent::WaitClick) if passed => {}
                kind if is_event(kind) && events > 0 => events -= 1,
                _ => break,
            }
            next += 1;
        }
        // 待っていたなら、同じ位置にある待ちに入る(無ければ続きを出す)
        let old_waits = old.waiting || old.finished;
        let (mut waiting, mut finished) = (false, false);
        if old_waits {
            match steps.get(next).map(|s| &s.kind) {
                Some(StepKind::Emit(TextEvent::WaitInput | TextEvent::WaitClick)) => waiting = true,
                Some(StepKind::Emit(TextEvent::Finished)) => finished = true,
                _ => {}
            }
            next += usize::from(waiting || finished);
        }

        // 時刻: 待っていれば待った長さを、文字送りの途中なら次に起きることまでの残りを保つ
        let time_of = |i: usize| steps.get(i).map_or(0.0, |s| f64::from(s.at));
        let before = next.checked_sub(1).map_or(0.0, time_of);
        let time = if waiting || finished {
            let start = f64::from(old.step_time(old.next.saturating_sub(1)));
            before + (old.time - start).max(0.0)
        } else if old_waits {
            before
        } else {
            let rest = f64::from(old.step_time(old.next)) - old.time;
            (time_of(next) - rest).min(time_of(next)).max(before)
        };
        // 進んだ `[l]` は、待たずに進んだことにする
        let done = next - usize::from(waiting);
        let resumed = self.clicks[page]
            .iter()
            .filter(|c| c.step < done)
            .map(|c| c.at)
            .collect();

        // 出来事が次のページの頭へ移ったとき(改ページの直後の `[voice a][wait 1]` など)は、そこで出さない
        self.muted = if shown == self.appear[page].len() {
            events
        } else {
            0
        };
        self.page = page;
        self.time = time;
        self.next = next;
        self.shown = shown;
        self.waiting = waiting;
        self.finished = finished;
        self.skipped = old.skipped && (waiting || finished);
        self.resumed = resumed;
        true
    }

    /// ページ `page` の最初の文字の、本文の先頭から数えた番号。
    fn page_base(&self, page: usize) -> usize {
        self.appear.iter().take(page).map(Vec::len).sum()
    }

    /// 本文の `at` 文字目まで表示した `old` に当たる、ページと、そのページの表示済みの文字の数。
    /// `entered` は、`at` 番目の文字があるページへもう進んでいるか(偽なら、最後に出た文字のページ)。
    fn page_for(&self, old: &Reveal, at: usize, entered: bool) -> (usize, usize) {
        // 文字の無いページ(`[p]` の連続など)は、同じ位置に並ぶ中の順番で合わせる
        if old.appear[old.page].is_empty() {
            let nth = old.appear[..old.page]
                .iter()
                .rev()
                .take_while(|a| a.is_empty())
                .count();
            let mut base = 0;
            let mut same = Vec::new();
            for (i, a) in self.appear.iter().enumerate() {
                if a.is_empty() && base == at {
                    same.push(i);
                }
                base += a.len();
            }
            if let Some(&page) = same.get(nth).or(same.last()) {
                return (page, 0);
            }
        }
        let glyph = if entered { at } else { at.saturating_sub(1) };
        let mut base = 0;
        for (i, a) in self.appear.iter().enumerate() {
            if glyph < base + a.len() {
                return (i, at - base);
            }
            base += a.len();
        }
        let last = self.appear.len() - 1;
        (last, self.appear[last].len())
    }

    /// 本文の `at` 文字目の直後にある出来事のうち、ページ `page` の時間割の `next` 番目より前の数。
    fn events_at(&self, at: usize, page: usize, next: usize) -> usize {
        let mut base = 0;
        let mut count = 0;
        for (i, steps) in self.timelines.iter().enumerate().take(page + 1) {
            let len = self.appear[i].len();
            if (base..=base + len).contains(&at) {
                let end = if i == page { next } else { steps.len() };
                let mut pos = base;
                for step in steps.iter().take(end) {
                    if matches!(step.kind, StepKind::Show(_)) {
                        pos += 1;
                    } else if pos == at && is_event(&step.kind) {
                        count += 1;
                    }
                }
            }
            base += len;
        }
        count
    }
}
