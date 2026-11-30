use appraiser_cli::{run, Env};
use appraiser_net::{ReqwestTransport, SystemClock, Transport};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let env = Env {
        vars: std::env::vars().collect(),
        transport: Box::new(|| {
            ReqwestTransport::with_defaults()
                .map(|t| Box::new(t) as Box<dyn Transport>)
                .map_err(|e| e.to_string())
        }),
        clock: Arc::new(SystemClock),
    };
    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    let code = run(&args, &mut stdin, &mut out, &mut err, &env);
    std::process::exit(code);
}
