resource "kubernetes_namespace_v1" "other" {
  metadata { name = "other" }
}

resource "kubernetes_config_map_v1" "owned" {
  for_each = {
    app   = kubernetes_namespace_v1.app.metadata[0].name
    other = kubernetes_namespace_v1.other.metadata[0].name
  }
  metadata {
    name      = "shared"
    namespace = each.value
  }
  data = { owner = each.key }
}
