use super::statuses::Error;
pub const GROUPS: [(&str, &str, &str); 7] = [
    ("blocks", "outward", "blocks"),
    ("blocks", "inward", "blocked_by"),
    ("relates", "outward", "relates_to"),
    ("duplicates", "outward", "duplicates"),
    ("duplicates", "inward", "duplicated_by"),
    ("clones", "outward", "clones"),
    ("clones", "inward", "cloned_by"),
];
pub struct Edge {
    pub task: i64,
    pub other: i64,
    pub kind: String,
}
impl Edge {
    pub fn new(task: i64, other: i64, kind: String, direction: &str) -> Result<Self, Error> {
        let (a, b) = match direction {
            "" | "outward" => (task, other),
            "inward" => (other, task),
            _ => return Err(Error::Invalid("direction must be outward or inward")),
        };
        if a == b {
            return Err(Error::Invalid("A task cannot be related to itself"));
        }
        let (task, other) = match kind.as_str() {
            "blocks" => (b, a),
            "duplicates" | "clones" => (a, b),
            "relates" => (a.min(b), a.max(b)),
            _ => {
                return Err(Error::Invalid(
                    "type must be one of blocks, relates, duplicates, clones",
                ))
            }
        };
        Ok(Self { task, other, kind })
    }
    pub fn group(&self, id: i64) -> Option<usize> {
        let outward = match self.kind.as_str() {
            "blocks" => id == self.other,
            "relates" => true,
            _ => id == self.task,
        };
        GROUPS
            .iter()
            .position(|&(kind, d, _)| kind == self.kind && (d == "outward") == outward)
    }
}
