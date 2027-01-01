use super::{
    characters::{Characters, Clusters},
    field::FieldError,
};

pub(super) fn excess(rules: &impl Characters, text: &str, most: usize) -> Result<Option<usize>, FieldError> {
    if most == 0 || text.len() <= most {
        return Ok(None);
    }
    let (mut bytes, mut units) = (0, 0);
    for (cluster, _) in Clusters::new(rules, text)? {
        units += cluster.encode_utf16().count();
        if units > most {
            return Ok(Some(bytes));
        }
        bytes += cluster.len();
    }
    Ok(None)
}
