terraform {
  required_version = "= 1.9.8"
  required_providers {
    kubernetes = {
      source  = "hashicorp/kubernetes"
      version = "= 3.5.0"
    }
  }
}

provider "kubernetes" {
  config_path = "kubeconfig"
}

resource "kubernetes_namespace_v1" "app" {
  metadata { name = "app" }
}
