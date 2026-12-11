terraform {
  required_providers {
    azapi = {
      source  = "Azure/azapi"
      version = "= 2.14.0"
    }
    azuread = {
      source  = "hashicorp/azuread"
      version = "= 3.10.0"
    }
  }
}
