fn main() {
    sorta_next_build::generate_with_routes();
    sorta_next_build::stylesheet(&["styles/app.css"]);
    sorta_next_build::scripts("scripts");
}
