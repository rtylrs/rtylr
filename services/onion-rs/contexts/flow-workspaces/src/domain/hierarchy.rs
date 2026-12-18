use super::statuses::Error;
pub struct Node {
    pub id: i64,
    pub project: i64,
    pub epic: bool,
    pub parent: Option<i64>,
}
impl Node {
    pub fn place(
        &self,
        parent: &Self,
        has_children: bool,
    ) -> Result<(Option<i64>, Option<i64>), Error> {
        if self.epic {
            return Err(Error::Invalid("an epic cannot have a parent"));
        }
        let cycle = Error::Invalid("a task cannot be its own parent or ancestor");
        if self.id == parent.id {
            return Err(cycle);
        }
        if self.project != parent.project {
            return Err(Error::Invalid("parent must be in the same project"));
        }
        if parent.epic {
            return Ok((None, Some(parent.id)));
        }
        if parent.parent == Some(self.id) {
            return Err(cycle);
        }
        if parent.parent.is_some() || has_children {
            return Err(Error::Invalid(
                "the hierarchy is limited to epic, task and subtask",
            ));
        }
        Ok((Some(parent.id), None))
    }
}
