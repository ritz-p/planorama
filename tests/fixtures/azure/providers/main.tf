terraform {
  required_providers {
    msgraph = {
      source  = "microsoft/msgraph"
      version = "= 0.6.0"
    }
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
