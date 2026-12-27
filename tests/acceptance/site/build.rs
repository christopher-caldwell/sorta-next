fn main() {
    sorta_next_build::generate_with_route_builders(&[("article", "/articles/{slug}")]);
    sorta_next_build::stylesheet(&["styles/app.css"]);
    sorta_next_build::scripts("scripts");
}
