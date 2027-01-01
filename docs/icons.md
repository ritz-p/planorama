# Service labels and artwork migration

Planorama uses provider-aware service names in native, library, Wasm, SVG and
offline HTML output. AWS Architecture Icons are no longer bundled or embedded
(#632). AWS's response concerning distribution in third-party applications
motivated removal; this is not a claim that all use in architecture diagrams is
prohibited. No icon download, proxy or external icon URL is used.

## Configuration migration

Omit `--icon-mode`, or select `--icon-mode service-name`. TOML uses
`icon-mode = "service-name"`; Rust uses `IconMode::ServiceName`; Wasm options
use `"icon_mode":"service-name"`. All defaults select service names.
`IconMode::Icon` and the old `icon` string remain recognized only to return an
explicit invalid-options error. The `icon-artwork` Cargo feature is a deprecated
no-op for build compatibility; even `--all-features` includes no artwork.

## Classification and rendering

The existing exact resource-type and provider identity mappings remain the source
of service names. Foreign and unresolved providers do not gain AWS classification
from a type prefix. Unknown types retain their address and neutral presentation.
Service names wrap using shared measurement on spatial cards, container headings
and Logical Resources. Resource identity, action, managed/data state, relationships,
coverage and viewer operations retain their meaning.

Terraform artwork, including the original Planorama state-file SVG, and its
associated source licenses and notices are no longer bundled.
Cargo dependency notices and the repository licenses remain in release packages.

Old icon-enabled artifacts must not be republished as current builds. Rebuild native/Wasm distributions from the selected revision; local rebuilding alone does not replace deployed assets.

## Resource and service labels (#641)

Display names use verified provider identity and explicit exact resource types in
`src/services.rs`, independently of the old shared icon names. The audited overrides
distinguish VPC/Subnet, routes and route tables, gateways, endpoints and their
associations, security groups/rules, network ACLs, interfaces, Elastic IPs,
load balancers/listeners/targets, ECS/EKS members, RDS members/subnet groups/proxies,
S3 policy/notification/replication resources, and IAM identities/policies/attachments.
AMI/launch templates/configurations, Auto Scaling groups, EBS snapshots, EFS access
points/mount targets, KMS aliases, secret versions, log groups/streams and SNS
subscriptions also have explicit names instead of reusing their parent service label.
For example, `aws_subnet` is **Subnet**, `aws_vpc` is **VPC** and
`aws_iam_role` is **IAM Role**. Other verified services use the short-name fallback
below; unlisted names wrap in full. Unknown provider/type retains its existing
neutral fallback. No name, ARN, attribute value or resource-prefix inference is used.

Spatial labels share the top row with the operation heading. Shared display
metadata distinguishes resource-specific labels from broad service fallbacks.
A specific label such as `RDS Instance` suppresses the repeated standalone
Terraform type; a broad `RDS` label, missing label or unknown type retains it.
Cards reserve separate space for the label and external indicator. Fallback
types and operations wrap instead of being shortened; imports and complete
addresses appear below the measured heading. The label ends 8px inside the right edge.
Containers use their enclosing header's right edge; embedded members use their
own card's right edge. Embedded routes without a resource label retain their
type heading. Logical Resources retain their type-level group heading and show
one label to the right of each
action-section heading, with 12px clearance inside its frame; individual rows do
not repeat it. All locations
share 18px bold text, 11px measured character advance, 24px line height, 10px horizontal
and 4px vertical padding: a one-line background is 32px high. Measurements reserve
space before subsequent content. Long labels wrap at the available width and expand header height,
without reducing the font or truncating text. Logical action headings, counts,
labels and the gap between them are measured together before positioning rows.
Embedded members retain their complete address below the label and show the
operation in the separate heading. There is no smaller-label exception for
logical or embedded rows.

Embedded Terraform resources have a separate operation heading above their badges
and address, prefixed by the complete type when no specific label is displayed.
Long headings wrap and reserve their height in the parent layout. Import and state-removal
operations retain their composed labels. Inline route entries have no independent
Terraform identity and do not receive a resource-type heading.

Formal service names remain in SVG metadata. Subnet and VPC share the Network category. The
[label example](../examples/service-labels.svg) includes VPC/Subnet containment,
IAM actions, long addresses, data resources and foreign/unknown types.

| Formal service name | Fallback label (when no resource override applies) |
| --- | --- |
| Amazon EC2 | EC2 |
| Amazon S3 | S3 |
| AWS Lambda | Lambda |
| Amazon VPC | VPC |
| Amazon ECS | ECS |
| Amazon EKS | EKS |
| Amazon ECR | ECR |
| Amazon RDS | RDS |
| Amazon DynamoDB | DynamoDB |
| Amazon ElastiCache | ElastiCache |
| Amazon EFS | EFS |
| Amazon EBS | EBS |
| Amazon Simple Queue Service | SQS |
| Amazon Simple Notification Service | SNS |
| AWS Identity and Access Management | IAM |
| AWS Key Management Service | KMS |
| Elastic Load Balancing | ELB |
| Amazon CloudWatch | CloudWatch |
| Amazon Route 53 | Route 53 |
| Amazon CloudFront | CloudFront |

## Service category colors (#635)

Service badges use a slate background (`#e2e8f0`) and dark text (`#0f172a`) in the light diagram.
Compute, storage, network, IAM and neutral classifications remain available in
`data-service-category`. A provider symbol can retain its own accent.
The card border, operation text and legend use the action palette. A filled key
marks a nonzero deletion or replacement count. Read the operation label to
distinguish the two. Resource names include instance keys. The complete address
remains below the name, including when the name is abbreviated. Cards with
inferred placement reserve the extra line for that annotation.
