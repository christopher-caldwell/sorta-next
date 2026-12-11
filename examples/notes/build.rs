fn main() {
    pages_build::generate();
    pages_build::tailwind("styles/app.css");
    pages_build::scripts("scripts");
}
