impl Scene {
    pub(super) fn lab_rows(&self) -> std::collections::BTreeMap<&'static str, usize> {
        let Some(frame) = &self.frame else { return Default::default() };
        let mut seen = std::collections::HashSet::new();
        let mut bytes = 0;
        for item in &frame.items {
            if let Shape::Row(row, _) = &item.shape
                && seen.insert(Rc::as_ptr(row))
            {
                bytes += size_of::<retained::Row>() + row.len() * size_of::<Item>() + std::mem::size_of_val(&*row.pictures);
            }
        }
        std::collections::BTreeMap::from([
            ("rows", seen.len()),
            ("row_bytes", bytes),
            ("frame_items_bytes", std::mem::size_of_val(frame.items.as_slice())),
        ])
    }
}
