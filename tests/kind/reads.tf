data "kubernetes_config_map_v1" "lookup" {
  for_each = toset(["app", "default"])
  metadata {
    name      = "shared"
    namespace = each.key
  }
}
