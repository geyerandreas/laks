use sea_orm_migration::prelude::*;

fn main() {
    smol::block_on(async {
        cli::run_cli(laks_migration::Migrator).await;
    });
}
