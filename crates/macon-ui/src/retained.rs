//! Cây giữ lại (retained) nội bộ: arena nút với định danh [`NodeId`] và khoá segment của một đời nút.
//!
//! # Định danh hai lớp
//!
//! - `WidgetId` (đường dẫn, [`crate::id`]) và quy tắc reconcile 1-6 ở đầu [`crate::runtime`] là **hợp đồng công khai**,
//!   không đổi.
//! - [`NodeId`] `{ index, generation }` là định danh **nội bộ** của một **đời** nút: `UiRuntime` cấp một `NodeId` mới khi
//!   widget xuất hiện hoặc bị đặt lại (đổi loại, hoặc tổ tiên đổi loại), và thu hồi nó khi widget bị gỡ hoặc bị đặt lại.
//!   Ánh xạ `WidgetId -> NodeId` chỉ được cập nhật ở bước áp của `reconcile`. Mọi bộ nhớ đệm về sau (layout, lệnh vẽ theo
//!   nút) gắn với một `NodeId`: đời kết thúc thì `NodeId` cũ không còn tra được nữa, nên cache của nó tự mất hiệu lực.
//!   Lý do có lớp này: `WidgetId` mang cả đường dẫn nên clone/băm tốn O(độ sâu); `NodeId` là 8 byte `Copy`.
//!
//! # Arena
//!
//! [`Arena`] giữ các ô (slot) theo chỉ số. Thu hồi một ô thì `generation` của ô **tăng ngay** (nên `NodeId` cũ không bao
//! giờ tra được nữa, kể cả sau khi ô được dùng lại) và ô vào danh sách trống; cấp mới lấy ô trống trước rồi mới nới
//! mảng. Ô có `generation` đã tới `u32::MAX` khi bị thu hồi thì **nghỉ hẳn** (không vào danh sách trống), để một
//! `NodeId` cũ không bao giờ trùng lại do tràn số. Bất biến (kiểm bằng `Arena::check` trong test): số ô sống bằng
//! `len`, mọi ô trong danh sách trống đều rỗng và không lặp, mọi ô rỗng khác là ô đã nghỉ (không rò ô).

use crate::id::WidgetId;
use std::hash::{Hash, Hasher};

/// Định danh nội bộ của một đời nút trong [`Arena`]. Chỉ so bằng/khác và tra trong arena đã cấp nó.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct NodeId {
    index: u32,
    generation: u32,
}

impl NodeId {
    /// Chỉ số ô.
    #[cfg(test)]
    pub(crate) fn index(self) -> u32 {
        self.index
    }

    /// Thế hệ của ô lúc cấp `NodeId` này.
    #[cfg(test)]
    pub(crate) fn generation(self) -> u32 {
        self.generation
    }
}

#[derive(Debug, Clone)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// Arena ô theo chỉ số, cấp [`NodeId`] có thế hệ (xem tài liệu module).
#[derive(Debug, Clone)]
pub(crate) struct Arena<T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    live: usize,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            live: 0,
        }
    }
}

impl<T> Arena<T> {
    /// Cấp một ô cho `value`: ô trống gần nhất nếu có (thế hệ đã tăng lúc thu hồi), không thì nới mảng (thế hệ 0).
    ///
    /// Panic chỉ khi đã có `u32::MAX` ô: mỗi ô ứng với một phần tử `Element` đang sống trong cây (hàng trăm byte mỗi phần
    /// tử), nên cây đó cần hàng trăm GiB bộ nhớ và không dựng được trước khi tới đây.
    pub(crate) fn insert(&mut self, value: T) -> NodeId {
        self.live += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.value = Some(value);
            return NodeId {
                index,
                generation: slot.generation,
            };
        }
        let Ok(index) = u32::try_from(self.slots.len()) else {
            panic!("arena nút: quá u32::MAX ô");
        };
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
        });
        NodeId {
            index,
            generation: 0,
        }
    }

    /// Thu hồi ô của `id` và trả giá trị của nó; `None` (không đổi gì) nếu `id` không còn sống. Thế hệ của ô tăng ngay;
    /// ô đã ở `u32::MAX` thì nghỉ hẳn.
    pub(crate) fn remove(&mut self, id: NodeId) -> Option<T> {
        let slot = self.slots.get_mut(id.index as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        let value = slot.value.take()?;
        self.live -= 1;
        if let Some(next) = slot.generation.checked_add(1) {
            slot.generation = next;
            self.free.push(id.index);
        }
        Some(value)
    }

    /// Giá trị của `id`, nếu `id` còn sống.
    pub(crate) fn get(&self, id: NodeId) -> Option<&T> {
        self.slots
            .get(id.index as usize)
            .filter(|slot| slot.generation == id.generation)
            .and_then(|slot| slot.value.as_ref())
    }

    /// Giá trị sửa được của `id`, nếu `id` còn sống.
    pub(crate) fn get_mut(&mut self, id: NodeId) -> Option<&mut T> {
        self.slots
            .get_mut(id.index as usize)
            .filter(|slot| slot.generation == id.generation)
            .and_then(|slot| slot.value.as_mut())
    }

    /// Số ô đang sống.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.live
    }

    /// Số ô đã cấp (sống, trống hay đã nghỉ): không bao giờ vượt số ô sống cùng lúc lớn nhất cộng số ô đã nghỉ.
    #[cfg(test)]
    pub(crate) fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Đặt thế hệ của ô trống `index` (chỉ test: dựng ô sắp tràn thế hệ mà không phải dùng lại ô 4 tỉ lần).
    #[cfg(test)]
    pub(crate) fn force_generation(&mut self, index: u32, generation: u32) {
        let slot = &mut self.slots[index as usize];
        assert!(slot.value.is_none(), "chỉ đặt thế hệ cho ô trống");
        slot.generation = generation;
    }

    /// Kiểm bất biến của arena (xem tài liệu module); `Err` mô tả chỗ sai đầu tiên.
    #[cfg(test)]
    pub(crate) fn check(&self) -> Result<(), String> {
        let occupied = self.slots.iter().filter(|s| s.value.is_some()).count();
        if occupied != self.live {
            return Err(format!("đếm sống {} nhưng có {occupied} ô sống", self.live));
        }
        let mut in_free = vec![false; self.slots.len()];
        for &index in &self.free {
            let Some(slot) = self.slots.get(index as usize) else {
                return Err(format!("ô trống {index} ngoài mảng"));
            };
            if slot.value.is_some() {
                return Err(format!("ô trống {index} đang có giá trị"));
            }
            if std::mem::replace(&mut in_free[index as usize], true) {
                return Err(format!("ô {index} lặp trong danh sách trống"));
            }
        }
        for (index, slot) in self.slots.iter().enumerate() {
            if slot.value.is_none() && !in_free[index] && slot.generation != u32::MAX {
                return Err(format!(
                    "rò ô {index}: rỗng, không trong danh sách trống, thế hệ {} chưa nghỉ",
                    slot.generation
                ));
            }
        }
        Ok(())
    }
}

/// Vai trò của một segment trong lệnh vẽ của một nút (một nút có thể phát nhiều segment: nội dung, vòng focus, thanh
/// cuộn...). Cùng với băm của `WidgetId` thành khoá segment ([`segment_key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(
    dead_code,
    reason = "khoá segment chưa có nơi dùng: macon-ui chưa phát Primitive::Segment vào DisplayList"
)]
pub(crate) enum SegmentRole {
    /// Lệnh vẽ của chính nút.
    Node,
    /// Vòng focus (vẽ sau cùng, ngoài thứ tự cây).
    FocusRing,
    /// Thanh cuộn của `ScrollView`.
    Scrollbar,
}

impl SegmentRole {
    fn tag(self) -> u64 {
        match self {
            Self::Node => 1,
            Self::FocusRing => 2,
            Self::Scrollbar => 3,
        }
    }
}

/// Băm 64 bit của `WidgetId` (O(độ sâu)): tính **một lần** mỗi đời nút, lúc `reconcile` cấp `NodeId`, rồi giữ trong
/// nút. Ổn định trong một tiến trình (`DefaultHasher::new` có khoá cố định); không hứa ổn định giữa các phiên bản Rust.
pub(crate) fn widget_hash(id: &WidgetId) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}

/// Khoá segment của vai trò `role` của nút có băm `widget_hash` (của [`widget_hash`]): O(1), không băm lại đường dẫn.
///
/// Phép trộn hai bước: `mix(mix(widget_hash) ^ tag(role) * K)`, `mix` là bộ trộn cuối của splitmix64 (song ánh trên
/// `u64`). Hệ quả:
/// - cùng một nút, vai trò khác nhau **luôn** cho khoá khác nhau (`mix` song ánh, các `tag * K` khác nhau);
/// - hai cặp (băm, vai trò) khác nhau **có thể** trùng khoá (3 × 2^64 đầu vào vào 2^64 khoá), với xác suất cỡ 2^-64 mỗi
///   cặp; không loại trừ được. Băm được trộn **trước** khi gặp vai trò, nên không có đồng nhất thức đại số đơn giản nào
///   trên băm (kiểu `h₂ = h₁ + C` hay `h₂ = h₁ ^ C` của phép trộn một bước) cho ra cặp trùng.
///
/// Engine chỉ đòi khoá duy nhất trong cùng một mức (các segment con của cùng một segment, hoặc của gốc list, kể cả
/// segment nằm trong nhóm clip của mức đó). Còn khoá trùng trong một mức thì mọi khung vẽ list đó bị tính là damage
/// toàn khung và được đếm ở `FrameStats::duplicate_segment_keys` (ADR 0017 QĐ-4, QĐ-8). Chưa dùng: engine đang ghim
/// đã có `Primitive::Segment` và `SegmentKey`, nhưng macon-ui chưa phát segment vào `DisplayList`; việc xử lý khoá trùng
/// làm cùng lúc nối khoá này vào engine (bọc giá trị này trong `SegmentKey`).
#[allow(
    dead_code,
    reason = "khoá segment chưa có nơi dùng: macon-ui chưa phát Primitive::Segment vào DisplayList"
)]
pub(crate) fn segment_key(widget_hash: u64, role: SegmentRole) -> u64 {
    mix64(mix64(widget_hash) ^ role.tag().wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

/// Bộ trộn cuối của splitmix64: song ánh trên `u64`, khuếch tán tốt (mỗi bit vào đổi khoảng nửa số bit ra).
fn mix64(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Key;
    use std::collections::HashSet;

    #[test]
    fn insert_get_remove_round_trip() {
        let mut arena = Arena::default();
        let a = arena.insert("a");
        let b = arena.insert("b");
        assert_eq!(arena.len(), 2);
        assert_eq!(arena.get(a), Some(&"a"));
        assert_eq!(arena.get(b), Some(&"b"));
        assert_eq!(arena.remove(a), Some("a"));
        assert_eq!(arena.get(a), None, "đời đã kết thúc không tra được");
        assert_eq!(arena.remove(a), None, "thu hồi hai lần không đổi gì");
        assert_eq!(arena.len(), 1);
        arena.check().unwrap();
    }

    #[test]
    fn reused_slot_gets_a_higher_generation_and_old_id_stays_dead() {
        let mut arena = Arena::default();
        let first = arena.insert(1);
        arena.remove(first);
        let second = arena.insert(2);
        assert_eq!(second.index(), first.index(), "ô trống được dùng lại");
        assert_eq!(second.generation(), first.generation() + 1);
        assert_eq!(arena.get(first), None, "NodeId cũ không trỏ vào đời mới");
        assert_eq!(arena.get_mut(first), None);
        assert_eq!(
            arena.remove(first),
            None,
            "NodeId cũ không thu hồi được đời mới"
        );
        assert_eq!(arena.get(second), Some(&2));
        assert_eq!(arena.slot_count(), 1);
        arena.check().unwrap();
    }

    #[test]
    fn slot_at_max_generation_retires_instead_of_wrapping() {
        let mut arena = Arena::default();
        let a = arena.insert('a');
        arena.remove(a);
        arena.force_generation(a.index(), u32::MAX);
        let last = arena.insert('b');
        assert_eq!(last.generation(), u32::MAX);
        assert_eq!(arena.remove(last), Some('b'));
        arena.check().unwrap();
        let next = arena.insert('c');
        assert_ne!(next.index(), last.index(), "ô đã nghỉ không được cấp lại");
        assert_eq!(arena.get(last), None);
        assert_eq!(arena.slot_count(), 2);
        arena.check().unwrap();
    }

    #[test]
    fn check_reports_a_leaked_slot() {
        let mut arena = Arena::default();
        let a = arena.insert(());
        arena.remove(a);
        arena.free.clear();
        assert!(arena.check().unwrap_err().contains("rò ô"));
    }

    #[test]
    fn segment_keys_are_stable_and_distinct_per_role() {
        let id = WidgetId::root()
            .keyed_child(Key::new("a"))
            .positional_child(3);
        let h = widget_hash(&id);
        assert_eq!(h, widget_hash(&id.clone()), "cùng id, cùng băm");
        let roles = [
            SegmentRole::Node,
            SegmentRole::FocusRing,
            SegmentRole::Scrollbar,
        ];
        let keys: HashSet<u64> = roles.iter().map(|&r| segment_key(h, r)).collect();
        assert_eq!(keys.len(), roles.len(), "mỗi vai trò một khoá");
        assert_eq!(
            segment_key(h, SegmentRole::Node),
            segment_key(h, SegmentRole::Node)
        );
    }

    #[test]
    fn segment_keys_of_many_ids_do_not_collide() {
        // 10.000 id gồm cả đoạn khoá và đoạn vị trí, hai tầng; mỗi id ba vai trò: 30.000 khoá khác nhau.
        let mut keys = HashSet::new();
        for i in 0..5_000 {
            let keyed = WidgetId::root().keyed_child(Key::new(format!("k{i}")));
            let positional = WidgetId::root().positional_child(i).positional_child(i % 7);
            for id in [keyed, positional] {
                let h = widget_hash(&id);
                for role in [
                    SegmentRole::Node,
                    SegmentRole::FocusRing,
                    SegmentRole::Scrollbar,
                ] {
                    assert!(
                        keys.insert(segment_key(h, role)),
                        "trùng khoá ở {id} {role:?}"
                    );
                }
            }
        }
        assert_eq!(keys.len(), 30_000);
    }

    /// Hằng `C` của phép trộn một bước cũ `mix(hash + tag * C)`: với nó mọi cặp `(h + (tag b - tag a) * C, a)` và
    /// `(h, b)` trùng khoá.
    const OLD_ROLE_STEP: u64 = 0x9E37_79B9_7F4A_7C15;

    const ROLES: [SegmentRole; 3] = [
        SegmentRole::Node,
        SegmentRole::FocusRing,
        SegmentRole::Scrollbar,
    ];

    #[test]
    fn hashes_offset_by_a_role_step_do_not_share_a_key() {
        // Đồng nhất thức của phép trộn cũ: `(h₁, FocusRing)` và `(h₁ + C, Node)` cho cùng một đầu vào bộ trộn. Kiểm cả
        // bản XOR của cùng ý (`h ^ (tag a * C) ^ (tag b * C)`), để phép sửa không chỉ đổi `+` thành `^`.
        let mut collisions = Vec::new();
        for h in [
            0,
            1,
            0xDEAD_BEEF,
            u64::MAX,
            OLD_ROLE_STEP,
            0x0123_4567_89AB_CDEF,
        ] {
            for a in ROLES {
                for b in ROLES {
                    if a == b {
                        continue;
                    }
                    let step = b.tag().wrapping_sub(a.tag()).wrapping_mul(OLD_ROLE_STEP);
                    let xor =
                        a.tag().wrapping_mul(OLD_ROLE_STEP) ^ b.tag().wrapping_mul(OLD_ROLE_STEP);
                    for other in [h.wrapping_add(step), h ^ xor] {
                        if segment_key(other, a) == segment_key(h, b) {
                            collisions.push((h, b, other, a));
                        }
                    }
                }
            }
        }
        assert!(collisions.is_empty(), "khoá trùng: {collisions:x?}");
    }

    #[test]
    fn hashes_in_a_role_step_progression_do_not_collide() {
        // 333.334 băm cách nhau đúng một bước cộng của phép trộn cũ, mỗi băm ba vai trò: phép trộn cũ trùng gần như
        // mọi khoá ở đây.
        let mut keys = HashSet::new();
        let mut collisions = 0usize;
        for i in 0..333_334u64 {
            let h = i.wrapping_mul(OLD_ROLE_STEP);
            for role in ROLES {
                if !keys.insert(segment_key(h, role)) {
                    collisions += 1;
                }
            }
        }
        assert_eq!(collisions, 0);
    }

    #[test]
    fn a_million_random_hash_role_pairs_do_not_collide() {
        // xorshift64* (khác họ với bộ trộn của khoá), seed cố định. Đếm cặp (băm, vai trò) **khác nhau** có cùng khoá.
        // Tính chất chung, không phải test tái hiện: phép trộn cũ cũng qua test này (băm ngẫu nhiên gần như không rơi
        // vào đồng nhất thức `h + C`); hai test trên mới bắt được nó.
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            state.wrapping_mul(0x2545_F491_4F6C_DD1D)
        };
        let mut seen: std::collections::HashMap<u64, (u64, SegmentRole)> =
            std::collections::HashMap::with_capacity(1_000_000);
        let (mut distinct, mut collisions) = (0usize, 0usize);
        for _ in 0..1_000_000 {
            let h = next();
            let role = ROLES[(next() % 3) as usize];
            match seen.insert(segment_key(h, role), (h, role)) {
                None => distinct += 1,
                Some(prev) if prev != (h, role) => collisions += 1,
                Some(_) => {}
            }
        }
        assert_eq!(collisions, 0, "{collisions} cặp khác nhau trùng khoá");
        assert!(
            distinct > 999_000,
            "đầu vào ngẫu nhiên lặp quá nhiều: {distinct}"
        );
    }

    #[test]
    fn keyed_and_positional_segments_hash_differently() {
        let keyed = WidgetId::root().keyed_child(Key::new("0"));
        let positional = WidgetId::root().positional_child(0);
        assert_ne!(widget_hash(&keyed), widget_hash(&positional));
    }
}
