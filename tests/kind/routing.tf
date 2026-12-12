variable "workloads" {
  type    = list(string)
  default = ["api", "worker"]
}

variable "selected" {
  default = "api"
}

resource "kubernetes_deployment_v1" "app" {
  for_each = toset(var.workloads)
  metadata {
    name      = each.key
    namespace = kubernetes_namespace_v1.app.metadata[0].name
  }
  spec {
    replicas = 1
    selector { match_labels = { app = each.key } }
    template {
      metadata { labels = { app = each.key } }
      spec {
        container {
          name  = each.key
          image = "registry.k8s.io/pause:3.10.1"
        }
      }
    }
  }
}

resource "kubernetes_service_v1" "api" {
  metadata {
    name      = "api"
    namespace = kubernetes_namespace_v1.app.metadata[0].name
  }
  spec {
    selector = { app = var.selected }
    port { port = 80 }
  }
}

resource "kubernetes_ingress_v1" "entry" {
  metadata {
    name      = "entry"
    namespace = kubernetes_namespace_v1.app.metadata[0].name
  }
  spec {
    rule {
      http {
        path {
          path      = "/api"
          path_type = "Prefix"
          backend {
            service {
              name = "api"
              port { number = 80 }
            }
          }
        }
      }
    }
  }
}
