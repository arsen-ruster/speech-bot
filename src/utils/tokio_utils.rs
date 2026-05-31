use tokio::task::JoinSet;

pub trait JoinSetMethods<T> {
    fn clean_finished(&mut self);
}

impl<T: 'static> JoinSetMethods<T> for JoinSet<T> {
    fn clean_finished(&mut self) {
        while self.try_join_next().is_some() {}
    }
}
