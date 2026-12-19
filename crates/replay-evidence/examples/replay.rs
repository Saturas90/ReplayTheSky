//! Print one synthetic snapshot from the embedded selection, with no I/O beyond stdout.
mod support;

use replay_evidence::adapters::case_a;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    support::cli::run(
        std::env::args().skip(1),
        |two_epochs| {
            if two_epochs {
                case_a::two_epochs()
            } else {
                case_a::pilot()
            }
        },
        std::io::stdout().lock(),
    )
}
