capture initial
terraform apply -input=false initial.plan
kubectl -n default create configmap shared --from-literal=owner=cluster
cp "$suite/reads.tf" .
capture reads
render reads
node "$suite/configmap.cjs"
