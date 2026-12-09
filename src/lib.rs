use std::error::Error;
use std::fs::{create_dir_all, write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use clap::{Parser, ValueEnum};
use indicatif::{ProgressBar, ProgressStyle};

pub type GenericError = Box<dyn Error + Send + Sync>;
pub type TclResult<T> = Result<T, GenericError>;

const DEFAULT_GRADLE_VERSION: &str = "9.9.3";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum AiAgent {
    None,
    Claude,
    Cursor,
    Copilot,
    Windsurf,
    All,
}

impl AiAgent {
    pub fn label(&self) -> &'static str {
        match self {
            AiAgent::None => "No AI Agent Configuration",
            AiAgent::Claude => "Claude Code (CLAUDE.md)",
            AiAgent::Cursor => "Cursor (.cursor/rules/spring-thymeleaf.mdc)",
            AiAgent::Copilot => "GitHub Copilot (.github/copilot-instructions.md)",
            AiAgent::Windsurf => "Windsurf (.windsurfrules)",
            AiAgent::All => "All Agents (Claude, Cursor, Copilot, Windsurf & AGENTS.md)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum DatabaseChoice {
    Postgres,
    H2,
    None,
}

impl DatabaseChoice {
    pub fn label(&self) -> &'static str {
        match self {
            DatabaseChoice::Postgres => "PostgreSQL (with Docker Compose)",
            DatabaseChoice::H2 => "H2 In-Memory (Zero-Docker Prototyping)",
            DatabaseChoice::None => "None (Stateless Web / UI Only)",
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    author,
    version,
    name = "tjcli",
    about,
    help_template = "{name} {version}\n{author}\n{about}\n\n{usage-heading} {usage}\n\n{all-args}"
)]
pub struct TclConfig {
    #[arg(short = 'a', long = "artifact-id", default_value = "thymeleafDemo")]
    pub artifact_id: String,

    #[arg(short = 'g', long = "group-id", default_value = "jsl.group")]
    pub group_id: String,

    #[arg(short = 'j', long = "java-version", default_value = "25")]
    pub java_version: String,

    #[arg(short = 'n', long = "app-name", default_value = "thymeleaf-demo-app")]
    pub app_name: String,

    #[arg(short = 'o', long = "node-version", default_value = "26.1.0")]
    pub node_version: String,

    #[arg(short = 'p', long = "port", default_value_t = 8080)]
    pub port: u16,

    #[arg(short = 'b', long = "build-image", default_value_t = false)]
    pub build_image: bool,

    #[arg(long = "image-name")]
    pub image_name: Option<String>,

    /// Specific container registry domain prefix or namespace (e.g. "ghcr.io/my-username" or "docker.io/library")
    #[arg(long = "registry")]
    pub registry: Option<String>,

    #[arg(short = 's', long = "with-security", default_value_t = true, action = clap::ArgAction::Set)]
    pub with_security: bool,

    /// Database backend configuration (postgres, h2, or none)
    #[arg(short = 'd', long = "db", value_enum, default_value_t = DatabaseChoice::Postgres)]
    pub db: DatabaseChoice,

    /// Include HTMX + Thymeleaf Layout Dialect with automatic Spring Security CSRF headers
    #[arg(long = "with-htmx", default_value_t = false, action = clap::ArgAction::Set)]
    pub with_htmx: bool,

    /// AI coding assistant rules/instructions to scaffold
    #[arg(long = "ai-agent", value_enum, default_value_t = AiAgent::None)]
    pub ai_agent: AiAgent,

    /// Initialize a Git repository on branch 'main' with an initial commit
    #[arg(long = "git-init", default_value_t = false, action = clap::ArgAction::Set)]
    pub git_init: bool,

    /// Skip running 'npm install' (useful for offline or fast dry-run generation)
    #[arg(long = "skip-npm", default_value_t = false)]
    pub skip_npm: bool,
}

fn create_spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::default_spinner()
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏", "✔"])
            .template("{spinner:.cyan.bold} {msg}")
            .unwrap(),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(Duration::from_millis(80));
    pb
}

fn detect_gradle_version() -> String {
    let output = match Command::new("gradle").arg("--version").output() {
        Ok(out) if out.status.success() => out,
        _ => return DEFAULT_GRADLE_VERSION.to_string(),
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in stdout.lines() {
        if let Some(rest) = line.trim().strip_prefix("Gradle ") {
            let version = rest.trim();
            if !version.is_empty()
                && version
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            {
                return version.to_string();
            }
        }
    }

    DEFAULT_GRADLE_VERSION.to_string()
}

fn get_gradle_wrapper_properties(gradle_version: &str) -> String {
    format!(
        "distributionBase=GRADLE_USER_HOME\n\
         distributionPath=wrapper/dists\n\
         distributionUrl=https\\://services.gradle.org/distributions/gradle-{gradle_version}-bin.zip\n\
         networkTimeout=10000\n\
         validateDistributionUrl=true\n\
         zipStoreBase=GRADLE_USER_HOME\n\
         zipStorePath=wrapper/dists\n"
    )
}

pub fn run(args: TclConfig) -> TclResult<()> {
    print_banner(&args.app_name);

    let root = Path::new(&args.artifact_id);
    let clean_artifact = root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("thymeleafDemo")
        .replace(['-', '.'], "");
    let package_segment = clean_artifact.to_lowercase();
    let class_prefix = uppercase_first(&clean_artifact);

    let scaffold_pb = create_spinner(&format!(
        "Scaffolding Spring Boot app '{}' inside '{}'...",
        args.app_name, args.artifact_id
    ));

    // Detect locally installed Gradle version once (falls back to "9.9.3" if missing/permission denied)
    let gradle_version = detect_gradle_version();

    // 1. Convert Group ID & Artifact ID package structure to safe paths
    let package_clean = format!("{}/{}", args.group_id.replace('.', "/"), package_segment);

    // Main Source Directories
    let java_package_path = root.join("src/main/java").join(&package_clean);
    let resources_css_path = root.join("src/main/resources/static/css");
    let resources_js_path = root.join("src/main/resources/static/js");
    let resources_templates_path = root.join("src/main/resources/templates");
    let resources_layouts_path = root.join("src/main/resources/templates/layouts");
    let github_workflow_path = root.join(".github/workflows");
    let gradle_wrapper_path = root.join("gradle/wrapper");

    // Test Directories
    let test_package_path = root.join("src/test/java").join(&package_clean);
    let test_resources_path = root.join("src/test/resources");

    create_dir_all(&java_package_path)?;
    create_dir_all(&resources_css_path)?;
    create_dir_all(&resources_js_path)?;
    create_dir_all(&resources_templates_path)?;
    if args.with_htmx {
        create_dir_all(&resources_layouts_path)?;
    }
    create_dir_all(&github_workflow_path)?;
    create_dir_all(&gradle_wrapper_path)?;
    create_dir_all(&test_package_path)?;
    create_dir_all(&test_resources_path)?;

    // 2. Build Tools & Gradle Wrapper Configuration
    write(
        root.join("build.gradle.kts"),
        get_gradle_config(
            &args.group_id,
            &clean_artifact,
            &args.java_version,
            &args.node_version,
            args.image_name.as_deref(),
            args.registry.as_deref(),
            args.with_security,
            args.db,
            args.with_htmx,
        ),
    )?;
    write(
        root.join("settings.gradle.kts"),
        format!("rootProject.name = \"{}\"\n", clean_artifact),
    )?;
    write(
        gradle_wrapper_path.join("gradle-wrapper.properties"),
        get_gradle_wrapper_properties(&gradle_version),
    )?;
    write(root.join("gradlew"), get_gradlew_sh())?;
    write(root.join("gradlew.bat"), get_gradlew_bat())?;
    set_executable_permission(&root.join("gradlew"));

    write(root.join("package.json"), get_package_json(args.with_htmx))?;
    write(root.join("vite.config.js"), get_vite_config())?;
    write(root.join(".gitignore"), get_gitignore())?;
    write(root.join("eslint.config.js"), get_eslint_config())?;
    write(root.join("tsconfig.json"), get_tsconfig_config())?;

    if args.db == DatabaseChoice::Postgres {
        write(
            root.join("compose.yaml"),
            get_docker_compose_config(&args.app_name, args.port),
        )?;
    }

    // 3. Spring Code Layer Generation
    write(
        root.join("src/main/resources/application.yml"),
        get_application_yml(&args.app_name, args.port, args.db),
    )?;
    write(
        java_package_path.join(format!("{}Application.java", class_prefix)),
        get_application_class(&args.group_id, &package_segment, &class_prefix),
    )?;
    write(
        java_package_path.join("HomeController.java"),
        get_home_controller(
            &args.group_id,
            &package_segment,
            args.with_security,
            args.with_htmx,
        ),
    )?;
    write(
        java_package_path.join("ViteWebConfig.java"),
        get_vite_config_class(&args.group_id, &package_segment),
    )?;

    if args.with_security {
        write(
            java_package_path.join("SecurityConfig.java"),
            get_security_config_class(&args.group_id, &package_segment, args.db),
        )?;
    }

    // 4. Spring Test Layer Generation
    write(
        test_package_path.join(format!("{}ApplicationTests.java", class_prefix)),
        get_application_test_class(&args.group_id, &package_segment, &class_prefix),
    )?;

    // 5. Stylesheets, TypeScript & UI Templates
    write(
        resources_css_path.join("input.css"),
        "@import \"tailwindcss\";\n@source \"../../../../../templates/**/*.html\";\n",
    )?;
    write(
        resources_js_path.join("main.ts"),
        get_main_ts(args.with_htmx, args.with_security),
    )?;

    if args.with_htmx {
        write(
            resources_layouts_path.join("base.html"),
            get_layout_base_html(args.with_security),
        )?;
        write(
            resources_templates_path.join("index.html"),
            get_index_html_with_layout(args.with_security),
        )?;
    } else {
        write(
            resources_templates_path.join("index.html"),
            get_index_html(args.with_security),
        )?;
    }

    // 6. GitHub Actions CI/CD Pipeline
    write(
        github_workflow_path.join("ci.yml"),
        get_github_workflow(&args.java_version, &args.node_version),
    )?;

    // 7. AI Agent Configuration Scaffolding
    write_ai_agent_configs(root, &args, &clean_artifact)?;

    scaffold_pb.finish_with_message(format!(
        "Scaffolded project files for '{}' (DB: {:?}, Security: {}, HTMX: {}, AI: {:?})",
        args.app_name, args.db, args.with_security, args.with_htmx, args.ai_agent
    ));

    // 8. Attempt Gradle Wrapper JAR hydration if global 'gradle' exists
    let wrapper_jar_path = root.join("gradle/wrapper/gradle-wrapper.jar");
    if !wrapper_jar_path.exists() {
        let gradle_pb = create_spinner(&format!(
            "Checking Gradle {} wrapper runtime...",
            gradle_version
        ));
        let wrapper_status = Command::new("gradle")
            .arg("wrapper")
            .arg("--gradle-version")
            .arg(&gradle_version)
            .current_dir(root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        match wrapper_status {
            Ok(s) if s.success() => {
                gradle_pb.finish_with_message(format!(
                    "Hydrated Gradle {} wrapper binaries.",
                    gradle_version
                ));
            }
            _ => {
                gradle_pb.finish_with_message(format!(
                    "Generated Gradle {} wrapper scripts (install Gradle or open in IDE to fetch wrapper JAR).",
                    gradle_version
                ));
            }
        }
    }

    // 9. Automated Node Dependencies Bootstrap
    if !args.skip_npm {
        let npm_pb = create_spinner("Installing Node dependencies via 'npm install'...");
        let npm_status = Command::new("npm")
            .arg("install")
            .arg("--loglevel=error")
            .arg("--no-audit")
            .current_dir(root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        match npm_status {
            Ok(status) if status.success() => {
                npm_pb.finish_with_message("Installed Node & Vite dependencies successfully.");
            }
            _ => {
                npm_pb.finish_with_message(
                    "⚠️ Skipped/failed 'npm install' (ensure Node.js v20+ is installed and run manually).",
                );
            }
        }
    }

    // 10. Conditional OCI Docker Image Generation (guarded by gradle-wrapper.jar presence)
    if args.build_image {
        let img_pb = create_spinner(
            "Building OCI container image via './gradlew bootBuildImage' (this may take a few minutes)...",
        );

        if !wrapper_jar_path.exists() {
            img_pb.finish_with_message(
                "⚠️ Skipped './gradlew bootBuildImage' (gradle-wrapper.jar not found; install Gradle or run 'gradle wrapper' first).",
            );
        } else {
            let gradle_executable = if cfg!(target_os = "windows") {
                "gradlew.bat"
            } else {
                "./gradlew"
            };

            let boot_build_status = Command::new(gradle_executable)
                .arg("bootBuildImage")
                .current_dir(root)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();

                        match boot_build_status {
                Ok(status) if status.success() => {
                    img_pb.finish_with_message("Built OCI container image inside Docker engine.");
                }
                _ => {
                    img_pb.finish_with_message(
                        "Skipped/failed OCI container build (ensure Docker daemon is running and execute './gradlew bootBuildImage').",
                    );
                }
            }
        }
    }

    // 11. Optional Git Repository Initialization
    if args.git_init {
        let git_pb = create_spinner("Initializing Git repository...");
        let git_status = Command::new("git")
            .arg("init")
            .current_dir(root)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();

        match git_status {
            Ok(status) if status.success() => {
                git_pb.finish_with_message("Initialized clean Git repository.");
            }
            _ => {
                git_pb.finish_with_message("Skipped/failed 'git init' (ensure Git is installed).");
            }
        }
    }

    println!(
        "\nProject '{}' is ready inside './{}' (Gradle {}).\n",
        args.app_name, args.artifact_id, gradle_version
    );

    Ok(())
}

#[cfg(unix)]
fn set_executable_permission(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(metadata) = std::fs::metadata(path) {
        let mut perms = metadata.permissions();
        perms.set_mode(0o755);
        let _ = std::fs::set_permissions(path, perms);
    }
}

#[cfg(not(unix))]
fn set_executable_permission(_path: &Path) {}

fn uppercase_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
    }
}

fn write_ai_agent_configs(root: &Path, args: &TclConfig, clean_artifact: &str) -> TclResult<()> {
    if args.ai_agent == AiAgent::None {
        return Ok(());
    }

    let instructions = get_ai_agent_instructions(args, clean_artifact);

    match args.ai_agent {
        AiAgent::None => {}
        AiAgent::Claude => {
            write(root.join("CLAUDE.md"), &instructions)?;
        }
        AiAgent::Cursor => {
            let cursor_dir = root.join(".cursor/rules");
            create_dir_all(&cursor_dir)?;
            let cursor_content = format!(
                "---\ndescription: Spring Boot 4 + Thymeleaf + Tailwind CSS v4 + Vite architecture rules\nglobs: [\"**/*.java\", \"**/*.html\", \"**/*.ts\", \"**/*.css\"]\nalwaysApply: true\n---\n\n{}",
                instructions
            );
            write(cursor_dir.join("spring-thymeleaf.mdc"), cursor_content)?;
        }
        AiAgent::Copilot => {
            write(
                root.join(".github/copilot-instructions.md"),
                &instructions,
            )?;
        }
        AiAgent::Windsurf => {
            write(root.join(".windsurfrules"), &instructions)?;
        }
        AiAgent::All => {
            write(root.join("CLAUDE.md"), &instructions)?;
            write(root.join("AGENTS.md"), &instructions)?;
            write(
                root.join(".github/copilot-instructions.md"),
                &instructions,
            )?;
            write(root.join(".windsurfrules"), &instructions)?;

            let cursor_dir = root.join(".cursor/rules");
            create_dir_all(&cursor_dir)?;
            let cursor_content = format!(
                "---\ndescription: Spring Boot 4 + Thymeleaf + Tailwind CSS v4 + Vite architecture rules\nglobs: [\"**/*.java\", \"**/*.html\", \"**/*.ts\", \"**/*.css\"]\nalwaysApply: true\n---\n\n{}",
                instructions
            );
            write(cursor_dir.join("spring-thymeleaf.mdc"), cursor_content)?;
        }
    }

    Ok(())
}

fn get_ai_agent_instructions(args: &TclConfig, clean_artifact: &str) -> String {
    let db_notes = match args.db {
        DatabaseChoice::Postgres => {
            "- **Database:** PostgreSQL (`org.postgresql:postgresql`) configured via `compose.yaml` (`postgres-db` on port 5432) and Spring Data JPA (`ddl-auto: update`)."
        }
        DatabaseChoice::H2 => {
            "- **Database:** H2 In-Memory database (`jdbc:h2:mem:appdb`) with H2 Console enabled at `/h2-console`."
        }
        DatabaseChoice::None => {
            "- **Database:** None configured (stateless web/UI application; do not add `@Entity` or `JpaRepository` unless requested)."
        }
    };

    let htmx_notes = if args.with_htmx {
        "- **HTMX & Layouts:** Uses `thymeleaf-layout-dialect` (`templates/layouts/base.html`) and `htmx.org`. Return Thymeleaf fragments (`\"index :: fragmentName\"`) for partial HTMX swaps. CSRF tokens are automatically attached to `htmx:configRequest` in `main.ts`."
    } else {
        "- **Templating:** Standard Thymeleaf HTML templates located in `src/main/resources/templates/`."
    };

    let security_notes = if args.with_security {
        "- **Spring Security:** Enabled via `SecurityConfig.java`. Default dev credentials: `admin` / `password`. Static assets (`/css/**`, `/js/**`, `/dist/**`) are whitelisted. Always include CSRF tokens in state-mutating forms."
    } else {
        "- **Spring Security:** Disabled (`--with-security false`)."
    };

    format!(
        r#"# Project Architecture & AI Assistant Guidelines ({app_name})

## Stack Overview
*   **Backend:** Java {java_version}, Spring Boot 4.1.1, Gradle Kotlin DSL (`build.gradle.kts`)
*   **Base Package:** `{group_id}.{pkg}`
*   **Frontend:** Thymeleaf + Vite 6 + Tailwind CSS v4 (`@tailwindcss/vite`) + TypeScript 5.7
{db_notes}
{htmx_notes}
{security_notes}

## Critical Conventions
1.  **Tailwind CSS v4 Only:** Do **NOT** create `tailwind.config.js` or `postcss.config.js`. All Tailwind configuration lives inside `src/main/resources/static/css/input.css` via `@import "tailwindcss";` and `@source` directives.
2.  **Dual-Mode Asset Loading (`dev` vs `prod`):**
    *   `ViteWebConfig.java` injects `activeProfile` (`"dev"` or `"prod"`) globally into every Thymeleaf model.
    *   In `dev` (`--spring.profiles.active=dev`), templates load assets directly from Vite HMR at `http://localhost:5173`.
    *   In `prod`, Gradle's `processResources` runs `npm run build` and outputs bundled assets to `src/main/resources/static/dist/`.
3.  **TypeScript & Linting:** Place client-side TypeScript in `src/main/resources/static/js/`. Ensure code passes `npm run lint` (`eslint.config.js` flat config) before finishing changes.
4.  **Java Best Practices:** Prefer constructor injection over `@Autowired` field injection, use Java {java_version} records for DTOs/view models, and keep controllers thin.
"#,
        app_name = args.app_name,
        java_version = args.java_version,
        group_id = args.group_id,
        pkg = clean_artifact.to_lowercase(),
        db_notes = db_notes,
        htmx_notes = htmx_notes,
        security_notes = security_notes,
    )
}

fn get_application_yml(app_name: &str, port: u16, db: DatabaseChoice) -> String {
    let db_section = match db {
        DatabaseChoice::Postgres => r#"  # 1. Database Connection Engine Setup (PostgreSQL)
  datasource:
    url: ${SPRING_DATASOURCE_URL:jdbc:postgresql://localhost:5432/appdb}
    username: ${SPRING_DATASOURCE_USERNAME:devuser}
    password: ${SPRING_DATASOURCE_PASSWORD:devpassword}
    driver-class-name: org.postgresql.Driver

  # 2. Hibernate / JPA Object Relational Mapping Setup
  jpa:
    database-platform: org.hibernate.dialect.PostgreSQLDialect
    hibernate:
      ddl-auto: update
    properties:
      hibernate:
        format_sql: true
    show-sql: true
"#
        .to_string(),
        DatabaseChoice::H2 => r#"  # 1. In-Memory H2 Database Setup
  datasource:
    url: jdbc:h2:mem:appdb;DB_CLOSE_DELAY=-1;DB_CLOSE_ON_EXIT=FALSE
    username: sa
    password: ""
    driver-class-name: org.h2.Driver

  h2:
    console:
      enabled: true
      path: /h2-console

  # 2. Hibernate / JPA Object Relational Mapping Setup
  jpa:
    hibernate:
      ddl-auto: update
    show-sql: true
"#
        .to_string(),
        DatabaseChoice::None => "  # Stateless mode: No datasource configured\n".to_string(),
    };

    format!(
        r#"spring:
  application:
    name: {app_name}

{db_section}
  # Dynamic Templating Architecture Setup
  thymeleaf:
    cache: false

  # Local Development Environment Utility Boosters
  devtools:
    restart:
      enabled: true
    livereload:
      enabled: true

server:
  port: {port}
"#,
        app_name = app_name,
        db_section = db_section,
        port = port
    )
}

fn get_application_test_class(group_id: &str, package_segment: &str, class_prefix: &str) -> String {
    format!(
        r#"package {group_id}.{package_segment};

import org.junit.jupiter.api.Test;
import org.springframework.boot.test.context.SpringBootTest;

@SpringBootTest
class {class_prefix}ApplicationTests {{

    @Test
    void contextLoads() {{
        // Basic sanity check to ensure Spring context loads properly
    }}

}}
"#
    )
}

fn get_vite_config_class(group_id: &str, package_segment: &str) -> String {
    format!(
        r#"package {group_id}.{package_segment};

import java.util.Arrays;
import org.springframework.context.annotation.Configuration;
import org.springframework.core.env.Environment;
import org.springframework.web.bind.annotation.ControllerAdvice;
import org.springframework.web.bind.annotation.ModelAttribute;

@Configuration
public class ViteWebConfig {{

    @ControllerAdvice
    public static class GlobalAttributesAdvice {{
        private final Environment environment;

        public GlobalAttributesAdvice(Environment environment) {{
            this.environment = environment;
        }}

        @ModelAttribute("activeProfile")
        public String activeProfile() {{
            return Arrays.stream(environment.getActiveProfiles())
                    .filter(profile -> "dev".equals(profile))
                    .findFirst()
                    .orElse("prod");
        }}
    }}
}}
"#
    )
}

fn get_security_config_class(
    group_id: &str,
    package_segment: &str,
    db: DatabaseChoice,
) -> String {
    let h2_rules = if db == DatabaseChoice::H2 {
        r#"
            .csrf(csrf -> csrf.ignoringRequestMatchers("/h2-console/**"))
            .headers(headers -> headers.frameOptions(frame -> frame.sameOrigin()))"#
    } else {
        ""
    };

    let h2_matcher = if db == DatabaseChoice::H2 {
        r#", "/h2-console/**""#
    } else {
        ""
    };

    format!(
        r#"package {group_id}.{package_segment};

import org.springframework.context.annotation.Bean;
import org.springframework.context.annotation.Configuration;
import org.springframework.security.config.annotation.web.builders.HttpSecurity;
import org.springframework.security.config.annotation.web.configuration.EnableWebSecurity;
import org.springframework.security.core.userdetails.User;
import org.springframework.security.core.userdetails.UserDetails;
import org.springframework.security.core.userdetails.UserDetailsService;
import org.springframework.security.provisioning.InMemoryUserDetailsManager;
import org.springframework.security.web.SecurityFilterChain;

@Configuration
@EnableWebSecurity
public class SecurityConfig {{

    @Bean
    public SecurityFilterChain securityFilterChain(HttpSecurity http) throws Exception {{
        http
            .authorizeHttpRequests(authorize -> authorize
                // Whitelist static assets and compiled Vite bundles
                .requestMatchers("/css/**", "/js/**", "/dist/**", "/favicon.ico"{h2_matcher}).permitAll()
                .anyRequest().authenticated()
            ){h2_rules}
            .formLogin(form -> form
.permitAll()
)
.logout(logout -> logout
.permitAll()
);
return http.build();
}}
@Bean
public UserDetailsService userDetailsService() {{
UserDetails user = User.withDefaultPasswordEncoder()
.username("admin")
.password("password")
.roles("USER")
.build();
return new InMemoryUserDetailsManager(user);
}}
}}
"#
)
}

#[allow(clippy::too_many_arguments)]
fn get_gradle_config(
    group_id: &str,
    artifact_id: &str,
    java_version: &str,
    node_version: &str,
    custom_image_name: Option<&str>,
    registry: Option<&str>,
    with_security: bool,
    db: DatabaseChoice,
    with_htmx: bool,
) -> String {
    let computed_image_name = match (registry, custom_image_name) {
        (Some(reg), Some(name)) => format!("{}/{}", reg.trim_end_matches('/'), name),
        (Some(reg), None) => format!("{}/{}", reg.trim_end_matches('/'), artifact_id.to_lowercase()),
        (None, Some(name)) => name.to_string(),
        (None, None) => format!("docker.io/library/{}:latest", artifact_id.to_lowercase()),
    };

    let should_publish = registry.is_some();

    let mut extra_deps = Vec::new();
    if with_security {
        extra_deps.push("    implementation(\"org.springframework.boot:spring-boot-starter-security\")");
    }
    if with_htmx {
        extra_deps.push("    implementation(\"nz.net.ultraq.thymeleaf:thymeleaf-layout-dialect:3.4.0\")");
    }
    match db {
        DatabaseChoice::Postgres => {
            extra_deps.push("    implementation(\"org.springframework.boot:spring-boot-starter-data-jpa\")");
            extra_deps.push("    runtimeOnly(\"org.postgresql:postgresql\")");
        }
        DatabaseChoice::H2 => {
            extra_deps.push("    implementation(\"org.springframework.boot:spring-boot-starter-data-jpa\")");
            extra_deps.push("    runtimeOnly(\"com.h2database:h2\")");
        }
        DatabaseChoice::None => {}
    }

    let extra_deps_block = if extra_deps.is_empty() {
        String::new()
    } else {
        format!("{}\n", extra_deps.join("\n"))
    };

    format!(
        r#"plugins {{
    java
    id("org.springframework.boot") version "4.1.1"
    id("io.spring.dependency-management") version "1.1.7"
    id("com.github.node-gradle.node") version "7.0.2"
}}

group = "{group_id}"
version = "0.0.1-SNAPSHOT"

java {{
    toolchain {{
        languageVersion.set(JavaLanguageVersion.of({java_version}))
    }}
}}

repositories {{
    mavenCentral()
}}

dependencies {{
    implementation("org.springframework.boot:spring-boot-starter-thymeleaf")
    implementation("org.springframework.boot:spring-boot-starter-web")
{extra_deps_block}    developmentOnly("org.springframework.boot:spring-boot-devtools")
    testImplementation("org.springframework.boot:spring-boot-starter-test")
}}

node {{
    version.set("{node_version}")
    download.set(true)
}}

tasks.named<org.springframework.boot.gradle.tasks.bundling.BootJar>("bootJar") {{
    archiveFileName.set("{artifact_id}.jar")
}}

tasks.named<org.springframework.boot.gradle.tasks.bundling.BootBuildImage>("bootBuildImage") {{
    imageName.set("{computed_image_name}")
    publish.set({should_publish})
    docker {{
        publishRegistry {{
            username.set(System.getenv("REGISTRY_USERNAME") ?: "")
            password.set(System.getenv("REGISTRY_PASSWORD") ?: "")
        }}
    }}
}}

tasks.named<com.github.gradle.node.npm.task.NpmTask>("npm_run_build") {{
    dependsOn(tasks.named("npmInstall"))
    inputs.dir("src/main/resources/static/css")
    inputs.dir("src/main/resources/static/js")
    inputs.file("vite.config.js")
    inputs.file("package.json")
    outputs.dir("src/main/resources/static/dist")
}}

tasks.named("processResources") {{
    dependsOn(tasks.named("npm_run_build"))
}}
"#
    )
}

fn get_application_class(group_id: &str, package_segment: &str, class_prefix: &str) -> String {
    format!(
        r#"package {group_id}.{package_segment};

import org.springframework.boot.SpringApplication;
import org.springframework.boot.autoconfigure.SpringBootApplication;

@SpringBootApplication
public class {class_prefix}Application {{
    public static void main(String[] args) {{
        SpringApplication.run({class_prefix}Application.class, args);
    }}
}}
"#
    )
}

fn get_home_controller(
    group_id: &str,
    package_segment: &str,
    with_security: bool,
    with_htmx: bool,
) -> String {
    let htmx_endpoint = if with_htmx {
        r#"
    @GetMapping("/ping")
    public String ping(Model model) {
        model.addAttribute("serverTime", java.time.LocalTime.now().withNano(0).toString());
        return "index :: pingResult";
    }
"#
    } else {
        ""
    };

    if with_security {
        format!(
            r#"package {group_id}.{package_segment};

import org.springframework.security.core.Authentication;
import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.GetMapping;

@Controller
public class HomeController {{

    @GetMapping("/")
    public String index(Model model, Authentication authentication) {{
        if (authentication != null && authentication.isAuthenticated()) {{
            model.addAttribute("username", authentication.getName());
            model.addAttribute("roles", authentication.getAuthorities().toString());
        }} else {{
            model.addAttribute("username", "Anonymous");
            model.addAttribute("roles", "None");
        }}
        return "index";
    }}
{htmx_endpoint}}}
"#
        )
    } else {
        format!(
            r#"package {group_id}.{package_segment};

import org.springframework.stereotype.Controller;
import org.springframework.ui.Model;
import org.springframework.web.bind.annotation.GetMapping;

@Controller
public class HomeController {{

    @GetMapping("/")
    public String index(Model model) {{
        model.addAttribute("username", "Developer");
        model.addAttribute("roles", "[PUBLIC_MODE]");
        return "index";
    }}
{htmx_endpoint}}}
"#
        )
    }
}

fn get_github_workflow(java_version: &str, node_version: &str) -> String {
    let major_node = node_version.split('.').next().unwrap_or("26");
    format!(
        r#"name: Java CI/CD DevOps Pipeline

on:
  push:
    branches: [ "main" ]
  pull_request:
    branches: [ "main" ]

jobs:
  build-and-test:
    runs-on: ubuntu-latest
    steps:
    - uses: actions/checkout@v4

    - name: Set up JDK {java_version}
      uses: actions/setup-java@v4
      with:
        java-version: '{java_version}'
        distribution: 'temurin'
        cache: 'gradle'

    - name: Set up Node.js {major_node}
      uses: actions/setup-node@v4
      with:
        node-version: '{major_node}'
        cache: 'npm'

    - name: Install Project Dependencies
      run: npm install

    - name: Execute Unattended Code Linting Validation
      run: npm run lint

    - name: Grant execute permission for gradlew
      run: chmod +x gradlew

    - name: Execute Project Test Suite
      run: ./gradlew test

    - name: Set up Docker Buildx
      if: github.ref == 'refs/heads/main' && github.event_name == 'push'
      uses: docker/setup-buildx-action@v3

    - name: Authenticate Container Registry
      if: github.ref == 'refs/heads/main' && github.event_name == 'push'
      uses: docker/login-action@v3
      with:
        registry: ${{{{ secrets.REGISTRY_URL || 'docker.io' }}}}
        username: ${{{{ secrets.REGISTRY_USERNAME }}}}
        password: ${{{{ secrets.REGISTRY_PASSWORD }}}}

    - name: Publish Production OCI Buildpack Image
      if: github.ref == 'refs/heads/main' && github.event_name == 'push'
      env:
        REGISTRY_USERNAME: ${{{{ secrets.REGISTRY_USERNAME }}}}
        REGISTRY_PASSWORD: ${{{{ secrets.REGISTRY_PASSWORD }}}}
      run: ./gradlew bootBuildImage -x test
"#,
        java_version = java_version,
        major_node = major_node
    )
}

fn get_docker_compose_config(app_name: &str, port: u16) -> String {
    format!(
        r#"services:
  # 1. Backing Relational Database Service Engine
  postgres-db:
    image: postgres:17-alpine
    container_name: {app_name}-database
    environment:
      POSTGRES_USER: devuser
      POSTGRES_PASSWORD: devpassword
      POSTGRES_DB: appdb
    ports:
      - "5432:5432"
    volumes:
      - pgdata:/var/lib/postgresql/data
    healthcheck:
      test: ["CMD-SHELL", "pg_isready -U devuser -d appdb"]
      interval: 5s
      timeout: 5s
      retries: 5

  # 2. Main Spring Boot Application Server Container Layer
  app-server:
    image: docker.io/library/{app_name}:latest
    container_name: {app_name}-server
    build:
      context: .
    environment:
      SPRING_PROFILES_ACTIVE: prod
      SERVER_PORT: "{port}"
      SPRING_DATASOURCE_URL: jdbc:postgresql://postgres-db:5432/appdb
      SPRING_DATASOURCE_USERNAME: devuser
      SPRING_DATASOURCE_PASSWORD: devpassword
    ports:
      - "{port}:{port}"
    depends_on:
      postgres-db:
        condition: service_healthy

volumes:
  pgdata:
    name: {app_name}-postgres-volume
"#,
        app_name = app_name.to_lowercase(),
        port = port
    )
}

fn get_tsconfig_config() -> &'static str {
    r#"{
  "compilerOptions": {
    "target": "ES2022",
    "module": "NodeNext",
    "moduleResolution": "NodeNext",
    "strict": true,
    "esModuleInterop": true,
    "skipLibCheck": true,
    "forceConsistentCasingInFileNames": true
  },
  "include": ["src/main/resources/static/js/**/*.ts", "eslint.config.js", "vite.config.js"]
}
"#
}

fn get_vite_config() -> &'static str {
    r#"import { defineConfig } from 'vite';
import tailwindcss from '@tailwindcss/vite';
import liveReload from 'vite-plugin-live-reload';

export default defineConfig({
  plugins: [
    tailwindcss(),
    liveReload('./src/main/resources/templates/**/*.html')
  ],
  server: {
    cors: true,
    strictPort: true,
    origin: 'http://localhost:5173'
  },
  build: {
    outDir: './src/main/resources/static/dist',
    emptyOutDir: true,
    manifest: true,
    rollupOptions: {
      input: {
        styles: './src/main/resources/static/css/input.css',
        main: './src/main/resources/static/js/main.ts'
      },
      output: {
        entryFileNames: 'js/[name].js',
        assetFileNames: 'css/tailwind.[ext]'
      }
    }
  }
});
"#
}

fn get_package_json(with_htmx: bool) -> &'static str {
    if with_htmx {
        r#"{
  "name": "thymeleaf-demo-frontend",
  "private": true,
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "lint": "eslint src/main/resources/static/js/*"
  },
  "dependencies": {
    "htmx.org": "^2.0.4"
  },
  "devDependencies": {
    "@tailwindcss/vite": "^4.0.0",
    "@types/eslint__js": "^8.42.3",
    "eslint": "^9.17.0",
    "tailwindcss": "^4.0.0",
    "typescript": "^5.7.0",
    "typescript-eslint": "^8.18.0",
    "vite": "^6.0.0",
    "vite-plugin-live-reload": "^3.0.2"
  }
}"#
    } else {
        r#"{
  "name": "thymeleaf-demo-frontend",
  "private": true,
  "version": "1.0.0",
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "lint": "eslint src/main/resources/static/js/*"
  },
  "devDependencies": {
    "@tailwindcss/vite": "^4.0.0",
    "@types/eslint__js": "^8.42.3",
    "eslint": "^9.17.0",
    "tailwindcss": "^4.0.0",
    "typescript": "^5.7.0",
    "typescript-eslint": "^8.18.0",
    "vite": "^6.0.0",
    "vite-plugin-live-reload": "^3.0.2"
  }
}"#
    }
}

fn get_main_ts(with_htmx: bool, with_security: bool) -> &'static str {
    match (with_htmx, with_security) {
        (true, true) => {
            r#"import htmx from 'htmx.org';

declare global {
  interface Window {
    htmx: typeof htmx;
  }
}

window.htmx = htmx;

// Automatically attach Spring Security CSRF header to all HTMX requests
document.body.addEventListener('htmx:configRequest', (event: Event) => {
  const customEvent = event as CustomEvent<{ headers: Record<string, string> }>;
  const tokenMeta = document.querySelector('meta[name="_csrf"]') as HTMLMetaElement | null;
  const headerMeta = document.querySelector('meta[name="_csrf_header"]') as HTMLMetaElement | null;

  if (tokenMeta && headerMeta) {
    customEvent.detail.headers[headerMeta.content] = tokenMeta.content;
  }
});

console.log('Vite + TypeScript + HTMX + CSRF Context Active');
"#
        }
        (true, false) => {
            r#"import htmx from 'htmx.org';

declare global {
  interface Window {
    htmx: typeof htmx;
  }
}

window.htmx = htmx;
console.log('Vite + TypeScript + HTMX Context Active');
"#
        }
        (false, _) => "console.log('Vite TypeScript Context Active');\n",
    }
}

fn get_layout_base_html(with_security: bool) -> &'static str {
    if with_security {
        r#"<!DOCTYPE html>
<html xmlns:th="http://thymeleaf.org" xmlns:layout="http://ultraq.net.nz" lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <meta name="_csrf" th:content="${_csrf.token}"/>
    <meta name="_csrf_header" th:content="${_csrf.headerName}"/>
    <title layout:title-pattern="$CONTENT_TITLE - $LAYOUT_TITLE">Spring Boot + Tailwind v4</title>

    <th:block th:if="${activeProfile == 'dev'}">
        <script type="module" src="http://localhost:5173/@vite/client"></script>
        <link rel="stylesheet" href="http://localhost:5173/src/main/resources/static/css/input.css">
        <script type="module" src="http://localhost:5173/src/main/resources/static/js/main.ts"></script>
    </th:block>

    <th:block th:unless="${activeProfile == 'dev'}">
        <link rel="stylesheet" th:href="@{/dist/css/tailwind.css}">
        <script type="module" th:src="@{/dist/js/main.js}"></script>
    </th:block>
</head>
<body class="bg-zinc-950 text-zinc-50 flex items-center justify-center min-h-screen">
    <main layout:fragment="content" class="w-full flex items-center justify-center p-4"></main>
</body>
</html>
"#
    } else {
        r#"<!DOCTYPE html>
<html xmlns:th="http://thymeleaf.org" xmlns:layout="http://ultraq.net.nz" lang="en">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title layout:title-pattern="$CONTENT_TITLE - $LAYOUT_TITLE">Spring Boot + Tailwind v4</title>

    <th:block th:if="${activeProfile == 'dev'}">
        <script type="module" src="http://localhost:5173/@vite/client"></script>
        <link rel="stylesheet" href="http://localhost:5173/src/main/resources/static/css/input.css">
        <script type="module" src="http://localhost:5173/src/main/resources/static/js/main.ts"></script>
    </th:block>

    <th:block th:unless="${activeProfile == 'dev'}">
        <link rel="stylesheet" th:href="@{/dist/css/tailwind.css}">
        <script type="module" th:src="@{/dist/js/main.js}"></script>
    </th:block>
</head>
<body class="bg-zinc-950 text-zinc-50 flex items-center justify-center min-h-screen">
    <main layout:fragment="content" class="w-full flex items-center justify-center p-4"></main>
</body>
</html>
"#
    }
}

fn get_index_html_with_layout(with_security: bool) -> &'static str {
    if with_security {
        concat!(
            "<!DOCTYPE html>\n",
            "<html xmlns:th=\"http://thymeleaf.org\" xmlns:layout=\"http://ultraq.net.nz\" layout:decorate=\"~{layouts/base}\" lang=\"en\">\n",
            "<head><title>Dashboard</title></head>\n",
            "<body>\n",
            "<div layout:fragment=\"content\" class=\"p-8 bg-zinc-900 border border-zinc-800 rounded-3xl text-center shadow-2xl max-w-md w-full space-y-6\">\n",
            "    <div>\n",
            "        <h1 class=\"text-4xl font-extrabold text-emerald-400\">Spring Boot + HTMX</h1>\n",
            "        <p class=\"mt-2 text-zinc-400\">Thymeleaf Layout + Vite + Tailwind v4 is live.</p>\n",
            "    </div>\n",
            "    <div class=\"p-4 bg-zinc-950 border border-zinc-800 rounded-2xl text-left space-y-2\">\n",
            "        <div class=\"flex justify-between items-center\">\n",
            "            <span class=\"text-sm font-medium text-zinc-500\">Current User:</span>\n",
            "            <span class=\"text-sm font-bold text-teal-400\" th:text=\"${username}\">Admin</span>\n",
            "        </div>\n",
            "        <div class=\"flex justify-between items-center\">\n",
            "            <span class=\"text-sm font-medium text-zinc-500\">Assigned Roles:</span>\n",
            "            <span class=\"text-xs font-mono bg-zinc-800 px-2 py-0.5 rounded text-zinc-300\" th:text=\"${roles}\">[ROLE_USER]</span>\n",
            "        </div>\n",
            "    </div>\n",
            "    <div class=\"space-y-3\">\n",
            "        <button hx-get=\"/ping\" hx-target=\"#ping-target\" hx-swap=\"outerHTML\" class=\"w-full bg-emerald-600 hover:bg-emerald-500 text-zinc-950 text-sm font-bold py-2.5 px-4 rounded-xl transition cursor-pointer\">Test HTMX Fragment Swap</button>\n",
            "        <div id=\"ping-target\" th:fragment=\"pingResult\" class=\"text-xs font-mono text-zinc-400\">\n",
            "            <span th:if=\"${serverTime}\" th:text=\"'Server responded at: ' + ${serverTime}\"></span>\n",
            "            <span th:unless=\"${serverTime}\">Ready for HTMX request...</span>\n",
            "        </div>\n",
            "    </div>\n",
            "    <form th:action=\"@{/logout}\" method=\"post\" class=\"w-full\">\n",
            "        <button type=\"submit\" class=\"w-full bg-zinc-800 hover:bg-zinc-700 active:bg-zinc-900 text-zinc-200 text-sm font-semibold py-2.5 px-4 rounded-xl transition duration-200 cursor-pointer\">Log Out Secure Session</button>\n",
            "    </form>\n",
            "</div>\n",
            "</body>\n",
            "</html>\n"
        )
    } else {
        concat!(
            "<!DOCTYPE html>\n",
            "<html xmlns:th=\"http://thymeleaf.org\" xmlns:layout=\"http://ultraq.net.nz\" layout:decorate=\"~{layouts/base}\" lang=\"en\">\n",
            "<head><title>Dashboard</title></head>\n",
            "<body>\n",
            "<div layout:fragment=\"content\" class=\"p-8 bg-zinc-900 border border-zinc-800 rounded-3xl text-center shadow-2xl max-w-md w-full space-y-6\">\n",
            "    <div>\n",
            "        <h1 class=\"text-4xl font-extrabold text-emerald-400\">Spring Boot + HTMX</h1>\n",
            "        <p class=\"mt-2 text-zinc-400\">Thymeleaf Layout + Vite + Tailwind v4 is live.</p>\n",
            "    </div>\n",
            "    <div class=\"space-y-3\">\n",
            "        <button hx-get=\"/ping\" hx-target=\"#ping-target\" hx-swap=\"outerHTML\" class=\"w-full bg-emerald-600 hover:bg-emerald-500 text-zinc-950 text-sm font-bold py-2.5 px-4 rounded-xl transition cursor-pointer\">Test HTMX Fragment Swap</button>\n",
            "        <div id=\"ping-target\" th:fragment=\"pingResult\" class=\"text-xs font-mono text-zinc-400\">\n",
            "            <span th:if=\"${serverTime}\" th:text=\"'Server responded at: ' + ${serverTime}\"></span>\n",
            "            <span th:unless=\"${serverTime}\">Ready for HTMX request...</span>\n",
            "        </div>\n",
            "    </div>\n",
            "</div>\n",
            "</body>\n",
            "</html>\n"
        )
    }
}

fn get_index_html(with_security: bool) -> &'static str {
    if with_security {
        concat!(
            "<!DOCTYPE html>\n",
            "<html xmlns:th=\"http://thymeleaf.org\" lang=\"en\">\n",
            "<head>\n",
            "    <meta charset=\"UTF-8\">\n",
            "    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n",
            "    <title>Spring Boot + Tailwind v4</title>\n",
            "    <th:block th:if=\"${activeProfile == 'dev'}\">\n",
            "        <script type=\"module\" src=\"http://localhost:5173/@vite/client\"></script>\n",
            "        <link rel=\"stylesheet\" href=\"http://localhost:5173/src/main/resources/static/css/input.css\">\n",
            "        <script type=\"module\" src=\"http://localhost:5173/src/main/resources/static/js/main.ts\"></script>\n",
            "    </th:block>\n",
            "    <th:block th:unless=\"${activeProfile == 'dev'}\">\n",
            "        <link rel=\"stylesheet\" th:href=\"@{/dist/css/tailwind.css}\">\n",
            "        <script type=\"module\" th:src=\"@{/dist/js/main.js}\"></script>\n",
            "    </th:block>\n",
            "</head>\n",
            "<body class=\"bg-zinc-950 text-zinc-50 flex items-center justify-center min-h-screen\">\n",
            "    <div class=\"p-8 bg-zinc-900 border border-zinc-800 rounded-3xl text-center shadow-2xl max-w-md w-full space-y-6\">\n",
            "        <div>\n",
            "            <h1 class=\"text-4xl font-extrabold text-emerald-400\">Spring Boot Secured</h1>\n",
            "            <p class=\"mt-2 text-zinc-400\">Thymeleaf + Vite + Tailwind v4 is live.</p>\n",
            "        </div>\n",
            "        <div class=\"p-4 bg-zinc-950 border border-zinc-800 rounded-2xl text-left space-y-2\">\n",
            "            <div class=\"flex justify-between items-center\">\n",
            "                <span class=\"text-sm font-medium text-zinc-500\">Current User:</span>\n",
            "                <span class=\"text-sm font-bold text-teal-400\" th:text=\"${username}\">Admin</span>\n",
            "            </div>\n",
            "            <div class=\"flex justify-between items-center\">\n",
            "                <span class=\"text-sm font-medium text-zinc-500\">Assigned Roles:</span>\n",
            "                <span class=\"text-xs font-mono bg-zinc-800 px-2 py-0.5 rounded text-zinc-300\" th:text=\"${roles}\">[ROLE_USER]</span>\n",
            "            </div>\n",
            "        </div>\n",
            "        <form th:action=\"@{/logout}\" method=\"post\" class=\"w-full\">\n",
            "            <button type=\"submit\" class=\"w-full bg-zinc-800 hover:bg-zinc-700 active:bg-zinc-900 text-zinc-200 text-sm font-semibold py-2.5 px-4 rounded-xl transition duration-200 cursor-pointer\">Log Out Secure Session</button>\n",
            "        </form>\n",
            "    </div>\n",
            "</body>\n",
            "</html>\n"
        )
    } else {
        concat!(
            "<!DOCTYPE html>\n",
            "<html xmlns:th=\"http://thymeleaf.org\" lang=\"en\">\n",
            "<head>\n",
            "    <meta charset=\"UTF-8\">\n",
            "    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n",
            "    <title>Spring Boot + Tailwind v4</title>\n",
            "    <th:block th:if=\"${activeProfile == 'dev'}\">\n",
            "        <script type=\"module\" src=\"http://localhost:5173/@vite/client\"></script>\n",
            "        <link rel=\"stylesheet\" href=\"http://localhost:5173/src/main/resources/static/css/input.css\">\n",
            "        <script type=\"module\" src=\"http://localhost:5173/src/main/resources/static/js/main.ts\"></script>\n",
            "    </th:block>\n",
            "    <th:block th:unless=\"${activeProfile == 'dev'}\">\n",
            "        <link rel=\"stylesheet\" th:href=\"@{/dist/css/tailwind.css}\">\n",
            "        <script type=\"module\" th:src=\"@{/dist/js/main.js}\"></script>\n",
            "    </th:block>\n",
            "</head>\n",
            "<body class=\"bg-zinc-950 text-zinc-50 flex items-center justify-center min-h-screen\">\n",
            "    <div class=\"p-8 bg-zinc-900 border border-zinc-800 rounded-3xl text-center shadow-2xl max-w-md w-full space-y-6\">\n",
            "        <div>\n",
            "            <h1 class=\"text-4xl font-extrabold text-emerald-400\">Spring Boot Ready</h1>\n",
            "            <p class=\"mt-2 text-zinc-400\">Thymeleaf + Vite + Tailwind v4 is live.</p>\n",
            "        </div>\n",
            "    </div>\n",
            "</body>\n",
            "</html>\n"
        )
    }
}

fn get_eslint_config() -> &'static str {
    r#"import js from "@eslint/js";
import globals from "globals";
import tseslint from "typescript-eslint";

export default tseslint.config(
    js.configs.recommended,
    ...tseslint.configs.recommended,
    {
        files: ["**/*.{js,ts}"],
        languageOptions: {
            ecmaVersion: "latest",
            sourceType: "module",
            globals: {
                ...globals.browser,
                ...globals.node
            }
        },
        rules: {
            "no-unused-vars": "warn",
            "no-console": "off",
            "@typescript-eslint/no-explicit-any": "warn"
        }
    }
);
"#
}

fn get_gradlew_sh() -> &'static str {
    concat!(
        "#!/bin/sh\n",
        "APP_HOME=$(cd \"$(dirname \"$0\")\" && pwd -P)\n",
        "CLASSPATH=$APP_HOME/gradle/wrapper/gradle-wrapper.jar\n",
        "if [ ! -f \"$CLASSPATH\" ]; then\n",
        "    echo \"Error: gradle-wrapper.jar not found at $CLASSPATH. Run 'gradle wrapper' once to download it.\" >&2\n",
        "    exit 1\n",
        "fi\n",
        "exec java -Xmx64m -Xms64m -Dorg.gradle.appname=gradlew -classpath \"$CLASSPATH\" org.gradle.wrapper.GradleWrapperMain \"$@\"\n"
    )
}

fn get_gradlew_bat() -> &'static str {
    concat!(
        "@echo off\n",
        "set APP_HOME=%~dp0\n",
        "set CLASSPATH=%APP_HOME%gradle\\wrapper\\gradle-wrapper.jar\n",
        "if not exist \"%CLASSPATH%\" (\n",
        "    echo Error: gradle-wrapper.jar not found. Run 'gradle wrapper' once to download it.\n",
        "    exit /b 1\n",
        ")\n",
        "java -Xmx64m -Xms64m \"-Dorg.gradle.appname=gradlew\" -classpath \"%CLASSPATH%\" org.gradle.wrapper.GradleWrapperMain %*\n"
    )
}

fn get_gitignore() -> &'static str {
    concat!(
        "# 1. Node / Frontend Toolchain Cache Repositories\n",
        "node_modules/\n",
        "npm-debug.log*\n",
        "yarn-debug.log*\n",
        "yarn-error.log*\n",
        ".pnpm-debug.log*\n",
        ".vite/\n\n",
        "# 2. Java / Spring / Gradle Build and Distribution Artifacts\n",
        "build/\n",
        "bin/\n",
        "out/\n",
        "target/\n",
        ".gradle/\n\n",
        "# Dynamically compiled asset bundles\n",
        "src/main/resources/static/dist/\n\n",
        "# Local Docker Multi-Container Volume Storage Mappings\n",
        ".pgdata/\n",
        "pgdata/\n\n",
        "# 3. IDE and Integrated Code Editors Workspace Configs\n",
        ".idea/\n",
        "*.iml\n",
        "*.ipr\n",
        "*.iws\n",
        ".vscode/\n",
        ".settings/\n",
        ".project\n",
        ".classpath\n\n",
        "# 4. Operating System Background Cache Overheads\n",
        ".DS_Store\n",
        "Thumbs.db\n"
    )
}

pub fn print_banner(app_name: &str) {
    let cyan = "\x1b[36m";
    let green = "\x1b[32m";
    let yellow = "\x1b[33m";
    let reset = "\x1b[0m";
    let bold = "\x1b[1m";

    println!(
        "{cyan}{bold}\n  _____    _  ____   _       ___ \n |_   _|  | |/ ___| | |     |_ _|\n   | | _  | | |     | |      | | \n   | || |_| | |___  | |___   | | \n   |_| \\___/ \\____| |_____| |___|\n                                 {reset}"
    );
    println!(
        "{green}{bold}  ✨ Thymeleaf + Java Spring + Tailwind v4 + Vite Scaffold {reset}"
    );
    println!(
        "  {yellow}===================================================={reset}"
    );
    println!(
        "  🚀 Preparing deployment matrix for target: {bold}'{app_name}'{reset}\n"
    );
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gradle_wrapper_properties_formats_version_url() {
        let props = get_gradle_wrapper_properties("9.9.3");
        assert!(props.contains(
            "distributionUrl=https\\://services.gradle.org/distributions/gradle-9.9.3-bin.zip"
        ));
        assert!(props.contains("validateDistributionUrl=true"));
    }

    #[test]
    fn test_detect_gradle_version_returns_valid_version_string() {
        let detected = detect_gradle_version();
        assert!(!detected.is_empty());
        assert!(detected
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'));
    }
}

