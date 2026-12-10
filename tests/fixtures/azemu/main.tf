terraform {
  required_version = "= 1.17.3"
  required_providers { azurerm = { source = "hashicorp/azurerm", version = "= 4.81.0" } }
}
provider "azurerm" {
  features {}
  metadata_host                   = "127.0.0.1:4567"
  resource_provider_registrations = "none"
  subscription_id                 = "00000000-0000-0000-0000-000000000000"
  tenant_id                       = "00000000-0000-0000-0000-000000000001"
  client_id                       = "00000000-0000-0000-0000-000000000002"
  client_secret                   = "azemu-mock-secret"
  use_cli                         = false
}
resource "azurerm_resource_group" "demo" {
  name     = "planorama-demo"
  location = "eastus"
}
resource "azurerm_virtual_network" "demo" {
  name                = "demo"
  address_space       = ["10.0.0.0/16"]
  location            = azurerm_resource_group.demo.location
  resource_group_name = azurerm_resource_group.demo.name
}
resource "azurerm_subnet" "demo" {
  name                 = "demo"
  address_prefixes     = [var.subnet_prefix]
  virtual_network_name = azurerm_virtual_network.demo.name
  resource_group_name  = azurerm_resource_group.demo.name
}
variable "subnet_prefix" {
  type    = string
  default = "10.0.1.0/24"
}
