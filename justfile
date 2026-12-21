set positional-arguments

default:
    @just --list

# Install dependencies, build Rust tools and cache the verified public starting model.
train-setup:
    cargo build --locked --release --target-dir target -p inkcommons-synth -p inkcommons-eval -p inkcommons-preprocess-ffi
    julia --startup-file=no --project=ml -e 'using Pkg; Pkg.instantiate()'
    julia --startup-file=no --project=ml ml/scripts/campaign.jl setup

# Fine-tune independently on synthetic ink. Example: just train 42 3
train seed="random" runs="1" profile="standard":
    @julia --startup-file=no --threads=1 --project=ml ml/scripts/campaign.jl train "$1" "$2" "$3"
