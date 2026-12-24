//! Giá trị `RadioGroup` và `Slider` đã phát mà `view` chưa trả lời (U-FORMS).
//!
//! App giữ giá trị, còn chỉ mục input mang giá trị của lần `view` gần nhất. Nhiều thao tác có thể tới trước lần `view` kế; so chúng với giá
//! trị của chỉ mục thì thao tác quay về giá trị cũ bị coi là không đổi gì. Vì vậy mỗi lần phát được nhớ ở đây và thao tác sau tính từ đó.
//! Áp một cây mới từ `view` thì quên hết: cây đó mang câu trả lời của app, kể cả khi app từ chối. Không dùng để vẽ.

use crate::id::WidgetId;

/// Giá trị đã phát sau cùng của mỗi widget từ lần `view` gần nhất.
#[derive(Debug, Clone, Default)]
pub(super) struct Sent<T>(Vec<(WidgetId, T)>);

impl<T: Copy> Sent<T> {
    pub(super) fn get(&self, id: &WidgetId) -> Option<T> {
        self.0
            .iter()
            .find(|(of, _)| of == id)
            .map(|&(_, value)| value)
    }

    pub(super) fn set(&mut self, id: &WidgetId, value: T) {
        match self.0.iter_mut().find(|(of, _)| of == id) {
            Some((_, last)) => *last = value,
            None => self.0.push((id.clone(), value)),
        }
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_widget_keeps_its_last_value() {
        let [a, b] = ["a", "b"].map(|key| WidgetId::from_keys([key]));
        let mut sent = Sent::default();
        sent.set(&a, 1);
        assert_eq!((sent.get(&a), sent.get(&b)), (Some(1), None));
        sent.set(&b, 2);
        sent.set(&a, 3);
        assert_eq!((sent.get(&a), sent.get(&b)), (Some(3), Some(2)));
        sent.clear();
        assert_eq!((sent.get(&a), sent.get(&b)), (None, None));
    }
}
