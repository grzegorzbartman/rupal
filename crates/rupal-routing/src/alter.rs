//! Route alter steps of the route build (`RoutingEvents::ALTER` subscribers)
//! that need no other subsystem.

use crate::RouteCollection;

/// `RouteMethodSubscriber::onRouteBuilding()` (priority 5000): a route
/// without methods gets `GET` and `POST`.
pub fn apply_default_methods(routes: &mut RouteCollection) {
    for (_, route) in routes.iter_mut() {
        if route.methods().is_empty() {
            route.set_methods(vec!["GET".to_owned(), "POST".to_owned()]);
        }
    }
}
