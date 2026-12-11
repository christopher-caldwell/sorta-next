fn main() {
    sorta_next_build::generate();
    sorta_next_build::tailwind("styles/app.css");
    sorta_next_build::scripts("scripts");
}
