#[macro_export]
/// Time a block of code and log to the global time recorder.
macro_rules! timeit {
    ($desc:expr, $code:block) => {{
        use $crate::utils::timing::GLOBAL_TIME_RECORDER;

        let _res = GLOBAL_TIME_RECORDER.timeit($desc, || $code);

        _res
    }};
}

#[macro_export]
/// Time a block of code and log to the global time recorder.
macro_rules! timeit_async {
    ($desc:expr, $fut:expr) => {{
        use $crate::utils::timing::GLOBAL_TIME_RECORDER;

        let _res = GLOBAL_TIME_RECORDER.timeit_async($desc, $fut);

        _res
    }};
}
