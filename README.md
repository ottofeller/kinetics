# Kinetics

Kinetics is a hosting platform for Rust applications that allows deploying all types of workloads by writing **only Rust code**.

```rust
#[endpoint(url_path = "/my-rest-endpoint", environment = {"SOME_VAR": "SomeVal"})]
pub async fn endpoint(
    _event: Request<()>,
    _secrets: &HashMap<String, String>,
    _config: &KineticsConfig,
) -> Result<Response<Body>, BoxError> {
    let resp = Response::builder()
        .status(200)
        .header("content-type", "text/html")
        .body("Hello!".into())?;

    Ok(resp)
}

#[cron(schedule = "rate(1 hour)")]
pub async fn cron(
    _secrets: &HashMap<String, String>,
    _config: &KineticsConfig,
) -> Result<(), BoxError> {
    println!("Started cron job");
    Ok(())
}

#[worker(fifo = true)]
pub async fn worker(
    records: Vec<QueueRecord>,
    _secrets: &HashMap<String, String>,
    _config: &KineticsConfig,
) -> Result<QueueRetries, BoxError> {
    let mut retries = QueueRetries::new();
    println!("Got records: {records:?}");
    Ok(retries)
}
```

Check out more examples [here](https://github.com/ottofeller/kinetics/tree/main/examples). Including REST API endpoints, queue workers, and cron jobs.

## Features

🦀 **Only Rust code**

Just apply attribute macro to your function, and Kinetics will handle the rest. No other tools required.

🚀 **Any workload**

Deploy REST API endpoints, queue workers, and cron jobs.

🏕️ **Works offline**

Run your functions locally, with no connection to the internet. Requests to DB and queues are served locally as well.

💿 **Comes with SQL database**

For every project we provision a SQL DB, with connection string being added to function config automatically.

🗃️ **Database migrations**

SQL migrations are built-in and require no additional configuration. They are applied automatically when a function is invoked locally.

📥 **Comes with queues**

When you launch a worker function, we automatically provision its queue. Other functions access the queue by simply importing the worker function.

🔑 **Secrets**

Automatically provision secrets from `.env.secrets` file or `KINETICS_SECRET_*` environment variables and make them available in your functions.

📚 **Logs**

Monitor your functions with just CLI. Each function gets its own stream of logs.

🔭 **Comes with OpenTelemetry**

Emit logs, metrics, and traces via the OpenTelemetry SDK — we spin up the collector automatically. One config line to export to any OTLP-compatible backend, including Datadog.

🤖 **No infrastructure management**

The infrastructure is always provisioned automatically.

🔌 **Vendor and framework agnostic**

We work hard to build kinetics in a way that does not lock you in to kinetics or any Rust framework. We encourage you to use open source libs over kinetics-specific ones wherever possible.

## Getting started

```bash
# 1. Install
cargo install kinetics

# 2. Login or sign up, you will receive auth code to this email
kinetics login <email>

# 3. Init a project from template
kinetics init test; cd test

# 4. Call the function locally
kinetics invoke TestBasicEndpointEndpoint

# 5. Deploy the entire project to the cloud
kinetics deploy

# 6. Alternatively you can deploy only selected functions
kinetics deploy TestBasicEndpointEndpoint

# 7. Faster way, but you lose rollbacks
kinetics deploy --hotswap TestBasicEndpointEndpoint
```

> Kinetics is currently in ⚠️ **active development** and may contain bugs or result in unexpected behavior. The service is free for the first **100,000 invocations** of your functions, regardless of the type of workload.
>
> If you have any issues, please contact us at support@kineticscloud.com.

## Documentation

Kinetics supports several types of workloads (functions): endpoint, worker, and cron.

#### Endpoint

A REST API endpoint. The following attribute macro parameters are available:

- `name`: Override the function name.
- `url_path`: The URL path of the endpoint. Required.
- `methods`: HTTP methods the endpoint accepts, e.g. `methods = ["GET", "POST"]`.
- `environment`: Environment variables.

[Example](https://github.com/ottofeller/kinetics/blob/main/examples/src/environment.rs).

#### Worker

A queue worker. When deployed, a corresponding queue gets provisioned automatically.

- `concurrency`: Max number of concurrent workers.
- `fifo`: Set to true to enable FIFO processing.
- `batch_size`: Max number of records processed in a single batch (1..10 for FIFO queues, 1..100 for standard ones).
- `dlq`: Name of the `dlq_worker` function consuming this worker's dead-letter queue; must be defined in the same file.
- `max_receive_count`: Attempts before the main queue drives a record to its DLQ (default 3).
- `environment`: Environment variables.

[Example](https://github.com/ottofeller/kinetics/blob/main/examples/src/basic/worker.rs).

#### DLQ worker

A dead-letter queue recovery handler.
Inherits FIFO setting from the main worker.
Settlement is owned by the handler - after exhausted attempts the message is lost.

- `concurrency`: Max number of concurrent workers (default 2).
- `batch_size`: Max number of records processed in a single batch.
- `environment`: Environment variables.

Note: across a redrive the message is new — `message_id` changes and
`receive_count` restarts.

A worker with its recovery handler:

```rust
/// Reject every message and after 3 attempts redrive to `log_dlq`.
#[worker(dlq = log_dlq, max_receive_count = 3)]
pub async fn process_jobs(
    records: Vec<QueueRecord>,
    _secrets: &HashMap<String, String>,
    _config: &KineticsConfig,
) -> Result<QueueRetries, BoxError> {
    let mut retries = QueueRetries::new();

    for record in &records {
        retries.add(&record.message_id.clone().unwrap_or_default());
    }

    Ok(retries)
}

/// Same handler signature as a worker; consumes the dead-letter queue,
/// logs the message and acknowledges it with an empty `QueueRetries`.
#[dlq_worker()]
pub async fn log_dlq(
    records: Vec<QueueRecord>,
    _secrets: &HashMap<String, String>,
    _config: &KineticsConfig,
) -> Result<QueueRetries, BoxError> {
    for record in &records {
        println!("DLQ: {}", record.body.clone().unwrap_or_default());
    }

    Ok(QueueRetries::new())
}
```

#### Cron

A regular job.

- `name`: Override the function name.
- `schedule`: We support [these](https://docs.aws.amazon.com/AWSCloudFormation/latest/UserGuide/aws-resource-scheduler-schedule.html#cfn-scheduler-schedule-scheduleexpression) types of expressions.
- `environment`: Environment variables.

[Example](https://github.com/ottofeller/kinetics/blob/main/examples/src/basic/cron.rs).

#### Env vars

Any workload macro accepts environment variables as a map of key-value pairs:
`environment = {"FOO": "BAR", "BAZ": "QUX"}`.

[Example](https://github.com/ottofeller/kinetics/blob/8cab4e6719b7dea944459ca59a82935d5e30e074/examples/src/environment.rs).

#### Secrets

Store secrets in `.env.secrets` file in the root directory of your crate. Kinetics will automatically pick it up and provision to all of your workloads in the second parameter of the function as `HashMap<String, String>`.

Alternatively store the secrets in environment variables starting with `KINETICS_SECRET_`. This way might be more suitable for CI/CD environments.

[Example](https://github.com/ottofeller/kinetics/blob/main/examples/src/secrets.rs).

#### Database

We automatically provision one SQL DB for each project. Also `kinetics invoke [Function name] --with-db` will automatically provision DB locally and replace the connection string with local endpoint.

You can then interact with it like you normally interact with a SQL DB, [example](https://github.com/ottofeller/kinetics/blob/main/examples/src/database.rs).

#### OpenTelemetry

Enable DataDog integration in the following way.

1. Set env var with DataDog API key:

```shell
export DD_API_KEY=NNN
```

2. Add `[observability]` section in `kinetics.toml`, with `dd_api_key_env` set to the env var name from the previous step:

```toml
[observability]
dd_api_key_env = "DD_API_KEY"
```

3. Deploy the example:

```shell
kinetics deploy ExamplesDatadogDatadog
```

4. Call the deployed function remotely, and then check the logs and metrics in DataDog dashboard (may take a few minutes to ingest):

```shell
kinetics invoke ExamplesDatadogDatadog --remote
```

### Examples

Try in `examples/` dir. These are the most frequently used commands with examples of input params.

Print out all available functions before deployment. Their names and URLs of REST API endpoints:

```sh
kinetics func list
```

Show only the functions of one workspace package:

```sh
kinetics func list --package examples
```

Invoke a function with JSON using `--payload` or `--payload-file`; worker payloads must be arrays, with one message per item:

```sh
kinetics invoke ExamplesBasicWorkerTest_worker --payload '[{"name": "John"}, {"name": "Jane"}]'
kinetics invoke ExamplesBasicEndpointTest_endpoint --payload-file endpoint-payload.json
```

Invoke endpoint with http headers:

```sh
kinetics invoke ExamplesBasicEndpointTest_endpoint --headers '{"Authorization": "Bearer 123"}'
```

Invoke endpoint with http method of an endpoint call:

```sh
kinetics invoke ExamplesBasicEndpointTest_endpoint --method GET
```

Invoke a function which needs a DB. DB gets provisioned locally and is fully operational, not just a mock for requests.

```sh
kinetics invoke ExamplesDatabaseDatabase --with-db
```

Invoke a function with a DB and applied migrations. The migrations are pulled from `migrations` folder within the project by default, or one can provide a custom path.

```sh
kinetics invoke ExamplesDatabaseDatabase --with-db --with-migrations my-migrations
```

Read and store files in the project storage. The storage runs in docker and keeps objects
as plain files in the project's `storage/` folder (`--with-storage <path>` tunes it).

```sh
kinetics invoke ExamplesStorageStorage --with-storage
```

Deploy entire project:

```sh
kinetics deploy
```

Deploy individual functions:

```sh
kinetics deploy ExamplesDatabaseDatabase,ExamplesBasicWorkerTest_worker
```

Build or deploy only the functions in one workspace package:

```sh
kinetics build --package examples
kinetics deploy --package examples
```

Deploy faster, but without the ability to roll back.

```sh
kinetics deploy --hotswap ExamplesDatabaseDatabase
```

Invoke a function remotely by automatically resolving function's name into the URL:

```sh
kinetics invoke ExamplesDatabaseDatabase --remote
```

Create a DB migration file:

```sh
kinetics migrations create init
# Creates ./migrations/20251124125730_init.up.sql
```

Apply DB migrations from a local folder to the production DB:

```sh
kinetics migrations apply
```

> ⚠️ **Note:** Do not mix DDL (`CREATE TABLE`, `ALTER TABLE`, etc.) and DML (`INSERT`, `UPDATE`, etc.) in the same migration file. Split them into separate files instead.

Output logs for a function:

```sh
kinetics func logs ExamplesBasicEndpointTest_endpoint
```

Output run statistics for a function:

```sh
kinetics func stats ExamplesBasicEndpointTest_endpoint
```

Use `tokio::sync::OnceCell` to have code run once before handling requests (e.g. initialize tracing library or get some constant values): [examples/src/init_once.rs](/examples/src/init_once.rs).

## CI/CD

### Initializing

A GitHub workflow is automatically created in projects initialized with `kinetics init`. If you need to add GitHub workflow in existing project do the following in the dir of the project:

```sh
kinetics cicd init
```

### Access token

To make GitHub workflow work you need to provide it with kinetics access token:

- After calling `kinetics init <project-name>`
- In your terminal run `kinetics auth tokens create` to get a token (you need to be logged in)
- Add it as `KINETICS_ACCESS_TOKEN` secret to your repo to enable deploys (check example below).

This workflow enables automatic cloud deployment of any update in the main branch.

### Secrets

In order to provide your functions with secrets residing in `.env.secrets` you need to add them to the `env` section of the `Run kinetics deploy` step with `KINETICS_SECRET_` prefix, e.g.:

```yaml
- name: Run kinetics deploy
  env:
    DEPLOY_DIR: .
    KINETICS_ACCESS_TOKEN: ${{ secrets.KINETICS_ACCESS_TOKEN }}
    KINETICS_SECRET_MY_SECRET: ${{ secrets.MY_SECRET }}
```

## Support & Community

- support@kineticscloud.com. Help with builds, deployments, and runtime.
- [GitHub Issues](https://github.com/ottofeller/kinetics/issues). Persistent bugs, and feature requests.
