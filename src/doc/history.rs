//! История отмены: снимки доски (дешёвые: штрихи и картинки общие).

use super::Doc;
use std::collections::VecDeque;

/// Сколько шагов отмены помнится.
const LIMIT: usize = 300;

#[derive(Default)]
pub struct History {
    undo: VecDeque<Doc>,
    redo: Vec<Doc>,
}

impl History {
    /// `before` — доска до изменения; само изменение уже сделано.
    pub fn push(&mut self, before: Doc) {
        self.undo.push_back(before);
        if self.undo.len() > LIMIT {
            self.undo.pop_front();
        }
        self.redo.clear();
    }

    /// Отмена: `doc` становится прошлой версией. Возвращает версию до отмены (чтобы
    /// перерисовать только разницу) или None, если отменять нечего.
    pub fn undo(&mut self, doc: &mut Doc) -> Option<&Doc> {
        let prev = self.undo.pop_back()?;
        self.redo.push(std::mem::replace(doc, prev));
        self.redo.last()
    }

    /// Повтор отменённого; как `undo`, только вперёд.
    pub fn redo(&mut self, doc: &mut Doc) -> Option<&Doc> {
        let next = self.redo.pop()?;
        self.undo.push_back(std::mem::replace(doc, next));
        self.undo.back()
    }

    /// Открыли другой файл: прошлые шаги к нему не относятся.
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.undo.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Ink;
    use eframe::egui::Color32;
    use std::sync::Arc;

    fn doc(n: usize) -> Doc {
        let s = Arc::new(Ink::new(vec![[1.0, 1.0]], Color32::BLACK, 3.0));
        Doc { strokes: vec![s; n], ..Default::default() }
    }

    #[test]
    fn undo_redo_and_limit() {
        let mut h = History::default();
        let mut d = doc(0);
        for n in 1..=LIMIT + 5 {
            h.push(std::mem::replace(&mut d, doc(n)));
        }
        assert_eq!(h.len(), LIMIT, "старые шаги забываются");
        assert_eq!(h.undo(&mut d).map(|old| old.strokes.len()), Some(LIMIT + 5));
        assert_eq!(d.strokes.len(), LIMIT + 4);
        assert!(h.can_redo());
        h.redo(&mut d);
        assert_eq!(d.strokes.len(), LIMIT + 5);
        h.push(doc(1));
        assert!(!h.can_redo(), "новое изменение стирает повторы");
        h.clear();
        assert!(!h.can_undo() && h.undo(&mut d).is_none());
    }
}
