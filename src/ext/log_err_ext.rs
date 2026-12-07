use std::panic::Location;

pub trait LogErrExt: Sized {
    #[track_caller]
    fn log_err(self) -> Self;

    #[track_caller]
    fn log_err_and_ignore(self) {
        let _ = self.log_err();
    }
}

impl<T> LogErrExt for Option<T> {
    #[track_caller]
    fn log_err(self) -> Self {
        if self.is_none() {
            let caller = Location::caller();
            tracing::error!(caller = caller.to_string(), "Option is None");
        }
        self
    }
}

impl<T, E> LogErrExt for Result<T, E>
where
    E: std::fmt::Debug,
{
    #[track_caller]
    fn log_err(self) -> Self {
        self.inspect_err(|e| tracing::error!(caller = Location::caller().to_string(), "{e:#?}"))
    }
}
