capture before
render before
terraform apply -input=false before.plan
kubectl -n app rollout status deployment/api --timeout=2m
kubectl -n app get deployment/api -o json > deployment.json
kubectl -n app get replicasets,pods -l app=api -o json > children.json
node "$suite/children.cjs"
capture refreshed
render refreshed
node "$suite/refresh.cjs"
