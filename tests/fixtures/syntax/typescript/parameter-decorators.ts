// Parameter decorators and parameter properties, as used by NestJS.
function before() {}

@Controller("cats")
export class CatsController {
  constructor(@Inject(TOKEN) private readonly cats: CatsService) {}

  @Get(":id")
  findOne(@Param("id") id: string): string {
    return this.cats.find(id);
  }
}

function after() {}
